use crate::mozaic_agenda::AgendaEvent;

pub fn sorted(events: &mut [AgendaEvent]) {
    events.sort_by(|one, other| {
        (!one.all_day, one.starts.0, one.ends.0, &one.id).cmp(&(
            !other.all_day,
            other.starts.0,
            other.ends.0,
            &other.id,
        ))
    });
}
