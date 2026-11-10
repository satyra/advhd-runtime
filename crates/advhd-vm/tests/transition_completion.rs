use advhd_vm::{
    consume_selected_transition, consume_transition_notification, TransitionCompletionHost,
};

struct Host {
    mos: bool,
    trace: Vec<String>,
}
impl TransitionCompletionHost for Host {
    fn clear_transition_capture(&mut self) {
        self.trace.push("cleanup".into());
    }
    fn has_mos(&mut self) -> bool {
        self.trace.push("query".into());
        self.mos
    }
    fn notify_mos(&mut self, present: bool) {
        self.trace.push(format!("notify{}", u8::from(present)));
    }
    fn reset_special_layers(&mut self) {
        self.trace.extend(["reset0".into(), "reset1".into()]);
    }
}

#[test]
fn completion_consumption_matches_original_dispatch_branches() {
    for row in
        include_str!("../../../tests/compatibility/ws2-transition-consumption-evidence.txt").lines()
    {
        let values: Vec<_> = row.split_whitespace().collect();
        let mut host = Host {
            mos: values[3] == "1",
            trace: vec![],
        };
        let mut active = true;
        if values[0] == "1" {
            consume_selected_transition(
                (values[1] == "1").then_some(&mut host),
                values[2] == "1",
                &mut active,
            );
        } else {
            consume_transition_notification(&mut host, values[2] == "1", &mut active);
        }
        assert_eq!(active, values[4] == "1", "{row}");
        let expected = if values[5] == "-" { "" } else { values[5] };
        assert_eq!(host.trace.join(","), expected, "{row}");
    }
}
