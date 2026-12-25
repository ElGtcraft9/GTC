use std::{fs, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub charging: bool,
}

pub fn read() -> Option<Battery> {
    let mut detected = false;
    let mut total = 0u32;
    let mut count = 0;
    let mut charging = false;
    for entry in fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        let path = entry.path();
        if !is(&path, "type", "Battery")
            || is(&path, "scope", "Device")
            || is(&path, "present", "0")
        {
            continue;
        }
        detected = true;
        charging |= is(&path, "status", "Charging");
        if let Ok(value) = fs::read_to_string(path.join("capacity")) {
            if let Ok(percent) = value.trim().parse::<u8>() {
                total += u32::from(percent.min(100));
                count += 1;
            }
        }
    }
    detected.then(|| Battery {
        percent: (count > 0).then(|| ((total + count / 2) / count) as u8),
        charging,
    })
}

fn is(path: &Path, property: &str, value: &str) -> bool {
    fs::read_to_string(path.join(property)).is_ok_and(|text| text.trim() == value)
}
