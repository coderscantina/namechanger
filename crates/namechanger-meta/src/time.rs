//! Calendar times from file formats to timestamps. A time without an offset is read in the
//! system time zone, as the `Value` contract says.

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::{Offset, TimeZone};

/// `offset` in seconds east of UTC. `None` for an invalid date.
pub(crate) fn civil(
    year: i16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    offset: Option<i32>,
) -> Option<Timestamp> {
    let to_i8 = |value: u8| i8::try_from(value).ok();
    let datetime = DateTime::new(
        year,
        to_i8(month)?,
        to_i8(day)?,
        to_i8(hour)?,
        to_i8(minute)?,
        to_i8(second)?,
        0,
    )
    .ok()?;
    match offset {
        Some(seconds) => Offset::from_seconds(seconds)
            .ok()?
            .to_timestamp(datetime)
            .ok(),
        None => TimeZone::system().to_timestamp(datetime).ok(),
    }
}
