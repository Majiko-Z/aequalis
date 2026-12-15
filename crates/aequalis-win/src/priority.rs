use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
    IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS, REALTIME_PRIORITY_CLASS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Idle,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
    Realtime,
}

impl Priority {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "idle" | "Idle" => Some(Self::Idle),
            "belowNormal" | "below_normal" | "BelowNormal" => Some(Self::BelowNormal),
            "normal" | "Normal" => Some(Self::Normal),
            "aboveNormal" | "above_normal" | "AboveNormal" => Some(Self::AboveNormal),
            "high" | "High" => Some(Self::High),
            "realtime" | "Realtime" => Some(Self::Realtime),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::BelowNormal => "belowNormal",
            Self::Normal => "normal",
            Self::AboveNormal => "aboveNormal",
            Self::High => "high",
            Self::Realtime => "realtime",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Idle => "空闲",
            Self::BelowNormal => "低于正常",
            Self::Normal => "正常",
            Self::AboveNormal => "高于正常",
            Self::High => "高",
            Self::Realtime => "实时",
        }
    }

    pub fn from_raw(raw: u32) -> Option<Self> {
        if raw == IDLE_PRIORITY_CLASS.0 {
            Some(Self::Idle)
        } else if raw == BELOW_NORMAL_PRIORITY_CLASS.0 {
            Some(Self::BelowNormal)
        } else if raw == NORMAL_PRIORITY_CLASS.0 {
            Some(Self::Normal)
        } else if raw == ABOVE_NORMAL_PRIORITY_CLASS.0 {
            Some(Self::AboveNormal)
        } else if raw == HIGH_PRIORITY_CLASS.0 {
            Some(Self::High)
        } else if raw == REALTIME_PRIORITY_CLASS.0 {
            Some(Self::Realtime)
        } else {
            None
        }
    }

    pub fn to_flag(self) -> PROCESS_CREATION_FLAGS {
        match self {
            Self::Idle => IDLE_PRIORITY_CLASS,
            Self::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
            Self::Normal => NORMAL_PRIORITY_CLASS,
            Self::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            Self::High => HIGH_PRIORITY_CLASS,
            Self::Realtime => REALTIME_PRIORITY_CLASS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Priority;

    #[test]
    fn names_round_trip() {
        for priority in [
            Priority::Idle,
            Priority::BelowNormal,
            Priority::Normal,
            Priority::AboveNormal,
            Priority::High,
            Priority::Realtime,
        ] {
            assert_eq!(Priority::parse(priority.as_str()), Some(priority));
        }
    }

    #[test]
    fn windows_constants_map() {
        assert_eq!(Priority::from_raw(0x40), Some(Priority::Idle));
        assert_eq!(Priority::from_raw(0x4000), Some(Priority::BelowNormal));
        assert_eq!(Priority::from_raw(0x20), Some(Priority::Normal));
        assert_eq!(Priority::from_raw(0x8000), Some(Priority::AboveNormal));
        assert_eq!(Priority::from_raw(0x80), Some(Priority::High));
        assert_eq!(Priority::from_raw(0x100), Some(Priority::Realtime));
        assert_eq!(Priority::from_raw(0x1), None);
    }
}
