//! The text of a STEP file. Each test is here because a fault in the reader went
//! unnoticed without it. The report is docs/research/break-step.md.

use heartwood_step::part21::{File, Value, decode_string};
use heartwood_step::read;

fn file(data: &str) -> String {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_NAME('a');\nFILE_SCHEMA(('b'));\nENDSEC;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n"
    )
}

/// The name of an instance, if the file has it.
fn name(f: &File, id: u64) -> Option<String> {
    let (name, _) = f.record(f.get(id)?).unwrap();
    Some(String::from_utf8(name.to_vec()).unwrap())
}

/// The largest whole number with 64 bits is 18446744073709551615. What comes after it
/// must not start again at 0.
#[test]
fn numbers_with_twenty_digits_do_not_start_again_at_zero() {
    let t = file("#1=A(18446744073709551617.,-36893488147419103233.,184467440737095516.17);");
    let f = File::parse(t.as_bytes()).unwrap();
    let (_, mut c) = f.record(f.get(1).unwrap()).unwrap();
    let two_64 = 65536.0f64 * 65536.0 * 65536.0 * 65536.0;
    assert_eq!(c.real().unwrap(), two_64);
    assert_eq!(c.real().unwrap(), -2.0 * two_64);
    assert_eq!(c.real().unwrap(), 184467440737095516.0);
}

#[test]
fn semicolons_and_quotes_in_comments_and_binaries_end_nothing() {
    let t = file("#1=A(1,/* it's; \" */ 2,\"0;1\",'x\"y');\n#2=B();");
    let f = File::parse(t.as_bytes()).unwrap();
    let (_, mut c) = f.record(f.get(1).unwrap()).unwrap();
    assert_eq!((c.integer().unwrap(), c.integer().unwrap()), (1, 2));
    assert!(matches!(c.value().unwrap(), Value::Binary(b"0;1")));
    assert_eq!(c.string().unwrap(), b"x\"y");
    assert_eq!(name(&f, 2).as_deref(), Some("B"));
}

#[test]
fn the_first_of_two_instances_with_one_number_counts() {
    // A table by number, and a sorted list where the numbers are far apart.
    for far in ["", "#900000000000=C();"] {
        let t = file(&format!("#5=A();#5=B();{far}"));
        assert_eq!(name(&File::parse(t.as_bytes()).unwrap(), 5).as_deref(), Some("A"));
    }
}

/// The numbers of the first section are larger than those of the second one.
#[test]
fn a_file_may_have_two_sections_of_data() {
    let t = file("#9000=A();\nENDSEC;\nDATA;\n#1=B();");
    let f = File::parse(t.as_bytes()).unwrap();
    assert_eq!(name(&f, 9000).as_deref(), Some("A"));
    assert_eq!(name(&f, 1).as_deref(), Some("B"));
}

#[test]
fn numbers_of_instances_are_not_cut_to_fewer_bits() {
    let t = file("#5=A(#4294967301,#18446744073709551621);");
    let f = File::parse(t.as_bytes()).unwrap();
    let (_, mut c) = f.record(f.get(5).unwrap()).unwrap();
    let id = c.reference().unwrap();
    assert_eq!(id, (1 << 32) + 5);
    assert!(f.get(id).is_none());
    assert!(c.reference().unwrap_err().message().contains("too large"));
}

#[test]
fn values_of_the_wrong_kind_are_refused() {
    let t = file("#1=A(2.5,.U.,2.,.5);");
    let f = File::parse(t.as_bytes()).unwrap();
    let (_, start) = f.record(f.get(1).unwrap()).unwrap();
    let mut c = start;
    assert!(c.integer().unwrap_err().message().contains("expected an integer"));
    let mut c = start;
    c.skip().unwrap();
    assert!(c.boolean().unwrap_err().message().contains("expected .T. or .F."));
    let mut c = start;
    c.skip().unwrap();
    c.skip().unwrap();
    assert_eq!(c.integer().unwrap(), 2);
    // A point in front of a digit starts a number and no enumeration.
    assert!(matches!(c.value().unwrap(), Value::Real(0.5)));
}

#[test]
fn a_mark_at_the_start_and_print_directives_are_stepped_over() {
    let t = format!("\u{feff}{}", file("#1=A(1,\\N\\2,\\F\\3);"));
    let f = File::parse(t.as_bytes()).unwrap();
    let (_, mut c) = f.record(f.get(1).unwrap()).unwrap();
    assert_eq!([c.integer().unwrap(), c.integer().unwrap(), c.integer().unwrap()], [1, 2, 3]);
}

#[test]
fn entries_of_the_header_are_found_by_their_whole_name() {
    let t = file("");
    let f = File::parse(t.as_bytes()).unwrap();
    assert_eq!(f.header("FILE_NAME").unwrap().string().unwrap(), b"a");
    assert!(f.header("FILE_SCHEMA").unwrap().more());
    assert!(f.header("FILE_SCHEMB").is_none());
}

/// U+1F980 is D83E DD80 in the form that `\X2\` has.
#[test]
fn two_halves_of_a_character_become_one() {
    assert_eq!(decode_string(b"\\X2\\D83EDD80\\X0\\!"), "\u{1f980}!");
    assert_eq!(decode_string(b"\\X2\\D83E\\X0\\!"), "\u{fffd}!");
}

#[test]
fn an_error_names_the_line_of_its_own_instance() {
    let import =
        read(file("#1=MANIFOLD_SOLID_BREP('a',#7);\n\n#2=MANIFOLD_SOLID_BREP('b',#8);").as_bytes())
            .unwrap();
    let lines: Vec<_> =
        import.warnings.iter().filter(|w| w.message.contains("left out")).map(|w| w.line).collect();
    assert_eq!(lines, [7, 9]);
}
