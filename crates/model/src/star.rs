//! The one request for a star at GitHub (`arrange-7`): when it may come. On how many days Weavr was used
//! here, up to the third, and that it was shown, stay in a file on this computer.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// It comes on the third day at the earliest.
pub const DAYS: u8 = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Star {
    /// Days on which Weavr was used; not counted any further than needed.
    pub days: u8,
    /// The last of them, from 1970 on.
    pub last_day: Option<i64>,
    /// It was shown. It never comes again, whatever became of it.
    pub shown: bool,
}

impl Star {
    /// `None`: there is no file, so nothing was shown yet. Of a broken one nobody knows that, and it
    /// rather never comes than twice.
    pub fn read(text: Option<&str>) -> Star {
        let Some(text) = text else { return Star::default() };
        let kept = serde_json::from_str::<Map<String, Value>>(text).ok();
        let kept = kept.and_then(|kept| serde_json::from_value(Value::Object(kept)).ok());
        kept.unwrap_or(Star { shown: true, ..Star::default() })
    }

    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Weavr is used on this day. `true` if that is to be written down.
    pub fn used_on(&mut self, day: i64) -> bool {
        if self.shown || self.days >= DAYS || self.last_day.is_some_and(|last| day <= last) {
            return false;
        }
        self.days += 1;
        self.last_day = Some(day);
        true
    }

    pub fn may_come(&self) -> bool {
        !self.shown && self.days >= DAYS
    }
}
