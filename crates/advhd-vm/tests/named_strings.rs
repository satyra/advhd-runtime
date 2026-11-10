use advhd_vm::*;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn limits() -> StringLimits {
    StringLimits {
        max_expansions: 16,
        max_units: 1024,
    }
}
fn fixture() -> NamedStrings {
    let mut map = NamedStrings::default();
    for line in include_str!("../../../tests/compatibility/ws2-named-set-evidence.txt").lines() {
        let v: Vec<_> = line.split('|').collect();
        map.assign(wide(v[0]), wide(v[1])).unwrap();
        assert_eq!(map.len(), v[2].parse::<usize>().unwrap());
        assert_eq!(map.dirty(), v[3] == "1");
        assert_eq!(map.get(&wide(v[0])).unwrap(), wide(v[1]));
    }
    map
}
#[test]
fn native_set_and_field_reader_evidence() {
    let map = fixture();
    for line in include_str!("../../../tests/compatibility/ws2-named-resolve-evidence.txt").lines()
    {
        let v: Vec<_> = line.split('|').collect();
        let mode = match v[0] {
            "6" => StringMode::Expanded,
            "9" => StringMode::Literal,
            "10" => StringMode::Resource,
            _ => panic!(),
        };
        assert_eq!(
            map.resolve(&wide(v[1]), mode, limits()).unwrap(),
            wide(v[2]),
            "{line}"
        );
    }
}
#[test]
fn cyclic_expansion_and_unknown_unicode_case_are_explicit_errors() {
    let mut map = fixture();
    map.assign(wide("@cycle"), wide("<@cycle>")).unwrap();
    assert_eq!(
        map.resolve(&wide("@cycle"), StringMode::Expanded, limits()),
        Err(NamedStringError::ExpansionLimit)
    );
    map.assign(wide("@unicode"), wide("é")).unwrap();
    assert_eq!(
        map.resolve(&wide("@unicode"), StringMode::Resource, limits()),
        Err(NamedStringError::UnsupportedCaseMapping)
    );
    assert_eq!(
        map.resolve(&wide("é"), StringMode::Resource, limits())
            .unwrap(),
        wide("é")
    );
    assert_eq!(
        map.resolve(
            &wide("<@a>"),
            StringMode::Expanded,
            StringLimits {
                max_units: 4,
                ..limits()
            }
        ),
        Err(NamedStringError::LengthLimit)
    );
    let n = map.len();
    assert_eq!(
        map.assign(wide("bad"), vec![]),
        Err(NamedStringError::InvalidKey)
    );
    assert_eq!(map.len(), n);
}
fn decode(b: &[u8]) -> Result<Vec<u16>, ()> {
    Ok(b.iter().map(|&c| c as u16).collect())
}
#[test]
fn assignments_resolve_values_and_survive_call_return() {
    let main = b"\x6e@a\0one\0\x04sub\0\x6e@c\0@b\0";
    let sub = b"\x6e@b\0@a\0\x05";
    let p = NativeProgram::decode(main, 10).unwrap();
    let q = NativeProgram::decode(sub, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 4);
    vm.step_named_string(decode, limits()).unwrap();
    vm.step(|n| if n == b"sub" { Some(&q) } else { None })
        .unwrap();
    vm.step_named_string(decode, limits()).unwrap();
    vm.step(|_| None).unwrap();
    vm.step_named_string(decode, limits()).unwrap();
    assert_eq!(vm.named_strings().get(&wide("@c")).unwrap(), wide("one"));
    assert_eq!(vm.depth(), 0);
    let bad = NativeProgram::decode(b"\x6ebad\0value\0", 1).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&bad, vec![], 0).unwrap(), 1);
    assert!(matches!(
        vm.step_named_string(decode, limits()),
        Err(NamedStringStepError::State {
            error: NamedStringError::InvalidKey,
            ..
        })
    ));
    assert_eq!(vm.control().pc(), 0);
    assert!(vm.named_strings().is_empty());
    assert!(!vm.named_strings().dirty());
}
