use super::{clean_gpu_name, marketing_ram_gb, Module};
use std::fs;
use std::time::Instant;
use sysinfo::{MemoryRefreshKind, System};

pub struct StatsModule {
    enabled: bool,
    system: System,
    show_cpu: bool,
    show_ram: bool,
    show_temps: bool,
    show_specs: bool,
    /// Момент початку поточного циклу «звичайні метрики -> специфікації».
    cycle_started: Instant,

    cpu_temp_hwmon: String,
    gpu_temp_hwmon: String,
    fan_hwmon: String,
    gpu_card: String,

    gpu_vram_total_gb: f32,
    ram_total_gb: f32,

    specs_text: String,
    specs_interval_secs: u32,
    specs_duration_secs: u32,
}

fn read_file_raw(path: &str) -> Option<f32> {
    let val = fs::read_to_string(path).ok()?;
    val.trim().parse().ok()
}

fn read_hwmon(hwmon: &str, file: &str) -> Option<f32> {
    if hwmon.is_empty() {
        return None;
    }
    let val = read_file_raw(&format!("/sys/class/hwmon/{}/{}", hwmon, file))?;
    Some(val / 1000.0)
}

fn stable_ids(mut found: Vec<(String, String)>) -> Vec<(String, String)> {
    found.sort_by_key(|(name, dir)| {
        let number: u32 = dir.trim_start_matches("hwmon").parse().unwrap_or(u32::MAX);
        (name.clone(), number)
    });
    let mut previous = String::new();
    let mut nth = 1;
    for (name, _) in &mut found {
        nth = if *name == previous { nth + 1 } else { 1 };
        previous = name.clone();
        if nth > 1 {
            name.push_str(&format!("#{nth}"));
        }
    }
    found
}

/// Драйвери датчиків за призначенням, у порядку переваги (збіг за початком).
pub const CPU_DRIVERS: &[&str] = &["k10temp", "zenpower", "coretemp"];
pub const GPU_DRIVERS: &[&str] = &["amdgpu", "nouveau", "xe", "i915"];
pub const FAN_DRIVERS: &[&str] = &["nct", "it87", "it86", "asusec", "thinkpad"];

fn migrate(saved: &str, drivers: &[&str], ids: &[(String, String)]) -> String {
    let is_number = saved
        .strip_prefix("hwmon")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if !is_number {
        return saved.to_string();
    }
    drivers
        .iter()
        .find_map(|driver| ids.iter().find(|(id, _)| id.starts_with(driver)))
        .map(|(id, _)| id.clone())
        .unwrap_or_default()
}

impl StatsModule {
    pub fn new() -> Self {
        Self {
            enabled: false,
            // Раніше тут був System::new_all(): він сканує ВСІ процеси —
            // заміряно 71 мс і 2250 процесів, що назавжди лишаються в пам'яті,
            // хоча модулю потрібні лише завантаження CPU і пам'ять.
            system: System::new(),
            show_cpu: true,
            show_ram: true,
            show_temps: true,
            show_specs: false,
            cycle_started: Instant::now(),
            cpu_temp_hwmon: String::new(),
            gpu_temp_hwmon: String::new(),
            fan_hwmon: String::new(),
            gpu_card: String::new(),
            gpu_vram_total_gb: 0.0,
            ram_total_gb: 0.0,
            specs_text: String::new(),
            specs_interval_secs: 60,
            specs_duration_secs: 5,
        }
    }

    pub fn set_show_cpu(&mut self, show: bool) { self.show_cpu = show; }
    pub fn set_show_ram(&mut self, show: bool) { self.show_ram = show; }
    pub fn set_show_temps(&mut self, show: bool) { self.show_temps = show; }
    pub fn set_show_specs(&mut self, show: bool) { self.show_specs = show; }

    pub fn set_cpu_temp_hwmon(&mut self, v: String) { self.cpu_temp_hwmon = Self::hwmon_dir(v); }
    pub fn set_gpu_temp_hwmon(&mut self, v: String) { self.gpu_temp_hwmon = Self::hwmon_dir(v); }
    pub fn set_fan_hwmon(&mut self, v: String) { self.fan_hwmon = Self::hwmon_dir(v); }
    pub fn set_gpu_card(&mut self, v: String) { self.gpu_card = v; }
    pub fn set_gpu_vram_total_gb(&mut self, v: f32) { self.gpu_vram_total_gb = v; }
    pub fn set_ram_total_gb(&mut self, v: f32) { self.ram_total_gb = v; }

    pub fn set_specs_text(&mut self, v: String) { self.specs_text = v; }
    pub fn set_specs_interval_secs(&mut self, v: u32) { self.specs_interval_secs = v.max(1); }
    pub fn set_specs_duration_secs(&mut self, v: u32) { self.specs_duration_secs = v.max(1); }

    /// Датчики як (стабільний id, тека hwmonN).
    ///
    /// Номер N ядро роздає в порядку завантаження драйверів, і після
    /// перезавантаження hwmon3 може виявитись іншим датчиком. Тому id — це
    /// назва драйвера («k10temp»), а для однакових — із номером («nvme#2»).
    fn hwmon_ids() -> Vec<(String, String)> {
        let mut found = Vec::new();
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let dir = entry.file_name().to_string_lossy().to_string();
                if let Ok(name) = fs::read_to_string(entry.path().join("name")) {
                    found.push((name.trim().to_string(), dir));
                }
            }
        }
        stable_ids(found)
    }

    pub fn list_hwmons() -> Vec<(String, String)> {
        Self::hwmon_ids()
    }

    /// Старі налаштування зберігали «hwmon3». Який датчик тоді мав цей номер,
    /// уже не дізнатись, тож вибираємо за призначенням, а не за номером.
    pub fn migrate_hwmon(saved: &str, drivers: &[&str]) -> String {
        migrate(saved, drivers, &Self::hwmon_ids())
    }

    /// Тека hwmonN для збереженого id; сам id, якщо датчика зараз немає.
    fn hwmon_dir(id: String) -> String {
        if id.is_empty() {
            return id;
        }
        Self::hwmon_ids()
            .into_iter()
            .find(|(known, _)| *known == id)
            .map_or(id, |(_, dir)| dir)
    }

    pub fn list_gpu_cards() -> Vec<String> {
        let mut result = Vec::new();
        if let Ok(entries) = fs::read_dir("/sys/class/drm") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("card") && !name.contains('-') {
                    let busy_path = entry.path().join("device/gpu_busy_percent");
                    if busy_path.exists() {
                        result.push(name);
                    }
                }
            }
        }
        result.sort();
        result
    }

    pub fn detect_specs() -> String {
        let mut lines = Vec::new();

        if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
            if let Some(line) = cpuinfo.lines().find(|l| l.starts_with("model name")) {
                if let Some(name) = line.split(':').nth(1) {
                    lines.push(name.trim().to_string());
                }
            }
        }

        if let Ok(output) = std::process::Command::new("lspci").arg("-mm").output() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if line.contains("VGA") || line.contains("3D controller") {
                    if let Some(idx) = line.find('"') {
                        let rest = &line[idx..];
                        let parts: Vec<&str> = rest.split('"').filter(|s| !s.trim().is_empty()).collect();
                        if parts.len() >= 3 {
                            lines.push(clean_gpu_name(&format!(
                                "{} {}",
                                parts[1].trim(),
                                parts[2].trim()
                            )));
                        }
                    }
                    break;
                }
            }
        }

        let mut ram_total_gb = 0.0f64;
        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
            if let Some(line) = meminfo.lines().find(|l| l.starts_with("MemTotal")) {
                if let Some(kb_str) = line.split_whitespace().nth(1) {
                    if let Ok(kb) = kb_str.parse::<f64>() {
                        ram_total_gb = kb / 1024.0 / 1024.0;
                    }
                }
            }
        }
        if ram_total_gb > 0.0 {
            // Те саме округлення, що й усюди: інакше тут писалося «RAM 31GB»,
            // а модуль «дані про систему» поруч показував 32.
            lines.push(format!("RAM {}GB", marketing_ram_gb(ram_total_gb)));
        }

        if let Ok(output) = std::process::Command::new("xrandr").output() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if line.contains('*') {
                    if let Some(mode) = line.split_whitespace().next() {
                        if let Some(hz_part) = line.split_whitespace().find(|s| s.contains('*')) {
                            // xrandr друкує поточний режим як «179.94*+»:
                            // спершу зірочка, потім плюс. Послідовні
                            // trim_end_matches('*') і ('+') знімали лише плюс,
                            // і в рядок потрапляло «179.94*Hz».
                            let hz = hz_part.trim_end_matches(['*', '+']);
                            lines.push(format!("Display {} {}Hz", mode, hz));
                        }
                        break;
                    }
                }
            }
        }

        lines.join("\n")
    }
}

impl Module for StatsModule {
    fn name(&self) -> &str { "Stats" }
    fn enabled(&self) -> bool { self.enabled }
    fn set_enabled(&mut self, enabled: bool) { self.enabled = enabled; }

    fn tick(&mut self) -> Option<String> {
        if !self.enabled {
            return None;
        }

        // Фаза рахується за реальним часом. Раніше лічильник тиків (1.5 с)
        // порівнювався з полями *_secs, тому «60 секунд» насправді означали
        // 90, а «5 секунд» показу — 7.5.
        if self.show_specs && !self.specs_text.trim().is_empty() {
            let cycle = (self.specs_interval_secs + self.specs_duration_secs).max(1) as f64;
            let phase = self.cycle_started.elapsed().as_secs_f64() % cycle;
            if phase >= self.specs_interval_secs as f64 {
                return Some(self.specs_text.clone());
            }
        }

        self.system.refresh_cpu_usage();
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());

        let mut lines = Vec::new();

        if self.show_cpu {
            let cpu_usage = self.system.global_cpu_usage();
            let cpu_temp = if self.show_temps {
                read_hwmon(&self.cpu_temp_hwmon, "temp1_input")
                    .map(|t| format!(" {}C", t as u32))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let cpu_fan = if self.show_temps && !self.fan_hwmon.is_empty() {
                read_file_raw(&format!("/sys/class/hwmon/{}/fan1_input", self.fan_hwmon))
                    .map(|r| format!(" {}rpm", r as u32))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            lines.push(format!("CPU {:.0}%{}{}", cpu_usage, cpu_temp, cpu_fan));
        }

        if self.show_temps && !self.gpu_card.is_empty() {
            let gpu_load = read_file_raw(&format!("/sys/class/drm/{}/device/gpu_busy_percent", self.gpu_card))
                .map(|v| format!("{:.0}%", v))
                .unwrap_or("?%".to_string());

            let gpu_temp = read_hwmon(&self.gpu_temp_hwmon, "temp1_input")
                .map(|t| format!(" {}C", t as u32))
                .unwrap_or_default();

            let vram_used_gb = read_file_raw(&format!("/sys/class/drm/{}/device/mem_info_vram_used", self.gpu_card))
                .map(|b| b / 1024.0 / 1024.0 / 1024.0)
                .unwrap_or(0.0);

            let vram_total_str = if self.gpu_vram_total_gb > 0.0 {
                format!("{:.0}", self.gpu_vram_total_gb)
            } else {
                "?".to_string()
            };

            lines.push(format!("GPU {}{} {:.1}/{}gb", gpu_load, gpu_temp, vram_used_gb, vram_total_str));
        }

        if self.show_ram {
            let used_bytes = self.system.used_memory() as f64;
            let total_bytes = self.system.total_memory() as f64;
            let ram_pct = (used_bytes / total_bytes * 100.0) as u32;
            let used_gb = used_bytes / 1024.0 / 1024.0 / 1024.0;

            // Без ручного значення округлюємо так само, як «дані про систему»,
            // інакше один модуль писав «31gb», а сусідній — «32gb».
            let total_str = if self.ram_total_gb > 0.0 {
                format!("{:.0}", self.ram_total_gb)
            } else {
                format!("{}", marketing_ram_gb(total_bytes / 1024.0 / 1024.0 / 1024.0))
            };

            lines.push(format!("RAM {}% {:.1}/{}gb", ram_pct, used_gb, total_str));
        }

        if lines.is_empty() {
            return None;
        }

        Some(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_phase_is_measured_in_seconds() {
        // B5: раніше фаза рахувалась у тиках (1.5 с кожен), тож «інтервал 1 с»
        // насправді означав 1.5 с, а «60 с» — півтори хвилини.
        let mut m = StatsModule::new();
        m.set_enabled(true);
        m.set_show_specs(true);
        m.set_specs_text("CPU / GPU / RAM".to_string());
        m.set_specs_interval_secs(1);
        m.set_specs_duration_secs(1);

        // одразу після старту циклу — звичайні метрики
        let first = m.tick().unwrap();
        assert!(!first.contains("CPU / GPU / RAM"), "на початку циклу — метрики");

        // через секунду має піти вікно показу характеристик
        std::thread::sleep(std::time::Duration::from_millis(1100));
        assert_eq!(m.tick().unwrap(), "CPU / GPU / RAM");
    }
}

#[cfg(test)]
mod detect_tests {
    #[test]
    fn old_hwmon_number_is_replaced_by_purpose() {
        use super::{migrate, CPU_DRIVERS, FAN_DRIVERS, GPU_DRIVERS};
        // hwmon1 зараз — пам'ять, хоча колись під цим номером був процесор
        let ids: Vec<_> = [("amdgpu", "hwmon5"), ("k10temp", "hwmon4"), ("spd5118", "hwmon1")]
            .map(|(id, dir)| (id.to_string(), dir.to_string()))
            .to_vec();
        assert_eq!(migrate("hwmon1", CPU_DRIVERS, &ids), "k10temp");
        assert_eq!(migrate("hwmon1", GPU_DRIVERS, &ids), "amdgpu");
        assert_eq!(migrate("hwmon1", FAN_DRIVERS, &ids), "", "краще нічого, ніж чужий датчик");
        assert_eq!(migrate("spd5118", CPU_DRIVERS, &ids), "spd5118", "вибір людини не чіпаємо");
        assert_eq!(migrate("", CPU_DRIVERS, &ids), "");
    }

    #[test]
    fn hwmon_ids_do_not_depend_on_boot_order() {
        let ids = |list: &[(&str, &str)]| -> Vec<String> {
            super::stable_ids(list.iter().map(|(n, d)| (n.to_string(), d.to_string())).collect())
                .into_iter()
                .map(|(id, _)| id)
                .collect()
        };
        let expected = vec!["amdgpu", "k10temp", "nvme", "nvme#2"];
        assert_eq!(
            ids(&[("nvme", "hwmon0"), ("nvme", "hwmon1"), ("k10temp", "hwmon2"), ("amdgpu", "hwmon3")]),
            expected
        );
        assert_eq!(
            ids(&[("amdgpu", "hwmon0"), ("nvme", "hwmon10"), ("k10temp", "hwmon1"), ("nvme", "hwmon2")]),
            expected
        );
    }

    #[test]
    fn xrandr_current_mode_marker_is_stripped() {
        // xrandr: «2560x1440    179.94*+»
        assert_eq!("179.94*+".trim_end_matches(['*', '+']), "179.94");
        assert_eq!("60.00*".trim_end_matches(['*', '+']), "60.00");
    }
}
