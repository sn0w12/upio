use std::time::Duration;

pub fn bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let value = bytes as f64;
    if value < 1000.0 {
        return format!("{value:.0} B");
    }
    let exp = (value.log10() / 1000.0_f64.log10()).floor() as usize;
    let exp = exp.min(UNITS.len() - 1);
    let value = value / 1000.0_f64.powi(exp as i32);
    format!("{value:.1} {}", UNITS[exp])
}

pub fn duration(duration: Duration) -> String {
    let seconds = duration.as_secs_f64();
    if seconds < 10.0 {
        format!("{seconds:.1}s")
    } else if seconds < 60.0 {
        format!("{:.0}s", seconds)
    } else {
        let minutes = (seconds / 60.0).floor() as u64;
        let rest = (seconds - minutes as f64 * 60.0).round() as u64;
        if rest == 0 {
            format!("{minutes}m")
        } else {
            format!("{minutes}m {rest}s")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_byte_sizes() {
        assert_eq!(bytes(500), "500 B");
        assert_eq!(bytes(1500), "1.5 KB");
        assert_eq!(bytes(1_000_000), "1.0 MB");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(duration(Duration::from_millis(1500)), "1.5s");
        assert_eq!(duration(Duration::from_secs(12)), "12s");
        assert_eq!(duration(Duration::from_secs(65)), "1m 5s");
    }
}
