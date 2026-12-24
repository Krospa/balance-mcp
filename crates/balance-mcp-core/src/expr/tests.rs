use super::*;

fn eval(source: &str) -> Result<f64, String> {
    let resolve = |name: &str| match name {
        "x" => Ok(Resolved::Slot(0)),
        "wave.hp" => Ok(Resolved::Slot(1)),
        "zero" => Ok(Resolved::Slot(2)),
        "k" => Ok(Resolved::Constant(10.0)),
        _ => Err(format!("unknown name '{name}'")),
    };
    let ast = parse(source).map_err(|e| e.to_string())?;
    let code = compile(&ast, &resolve).map_err(|e| e.to_string())?;
    code.eval(&[3.0, 80.0, 0.0], &mut [0.0; STACK])
        .map_err(|e| e.to_string())
}

#[test]
fn arithmetic_and_precedence() {
    for (source, expected) in [
        ("1 + 2 * 3", 7.0),
        ("(1 + 2) * 3", 9.0),
        ("10 - 4 - 3", 3.0),
        ("-x * -2", 6.0),
        ("7 % 4", 3.0),
        ("1.5e2 + .5", 150.5),
        ("wave.hp / k", 8.0),
        ("k - x * 2", 4.0),
    ] {
        assert_eq!(eval(source), Ok(expected), "{source}");
    }
}

#[test]
fn logic() {
    for (source, expected) in [
        ("x > 2 and x < 4", 1.0),
        ("x > 2 and 0", 0.0),
        ("5 or 0", 1.0),
        ("0 or x", 1.0),
        ("not x == 3", 0.0),
        ("not 0", 1.0),
        ("x < 2 or x >= 3", 1.0),
    ] {
        assert_eq!(eval(source), Ok(expected), "{source}");
    }
}

#[test]
fn functions() {
    for (source, expected) in [
        ("min(5, x, 9)", 3.0),
        ("max(1, x)", 3.0),
        ("clamp(x, 5, 9)", 5.0),
        ("clamp(x, 0, 2)", 2.0),
        ("floor(2.7) + ceil(2.1) + abs(-1)", 6.0),
        ("sqrt(16) + pow(2, x)", 12.0),
        ("ln(exp(0))", 0.0),
        ("if(x > 2, 10, 20)", 10.0),
    ] {
        assert_eq!(eval(source), Ok(expected), "{source}");
    }
}

#[test]
fn only_the_taken_branch_can_fault() {
    assert_eq!(eval("if(zero == 0, 1, 5 / zero)"), Ok(1.0));
    assert_eq!(eval("zero != 0 and 5 / zero > 1"), Ok(0.0));
    assert_eq!(eval("if(x, 1, 1 / 0)"), Ok(1.0));
}

#[test]
fn faults_are_never_hidden() {
    assert_eq!(eval("1 / zero"), Err("division by zero".into()));
    assert_eq!(eval("1 / 0"), Err("division by zero".into()));
    assert_eq!(eval("x % zero"), Err("division by zero".into()));
    for source in ["1 / zero > 5", "ln(zero) < 1", "min(1, exp(x * 1000))"] {
        assert!(eval(source).is_err(), "{source}");
    }
}

#[test]
fn syntax_errors_say_where_and_how_to_fix() {
    for (source, expected) in [
        ("x = 3", "use '=='"),
        ("x && 1", "use 'and'"),
        ("1 < x < 5", "cannot be chained"),
        ("min(1)", "2 or more arguments"),
        ("foo(1)", "unknown function 'foo'"),
        ("(1 + 2", "expected ')'"),
        ("1 +", "found end of expression"),
        ("", "found end of expression"),
        ("1 2", "unexpected number 2"),
        ("1.2.3", "not a number"),
        ("y + 1", "unknown name 'y' (at character 1)"),
        ("if(1, 2, y)", "unknown name 'y'"),
    ] {
        let error = eval(source).unwrap_err();
        assert!(error.contains(expected), "{source}: {error}");
    }
}

#[test]
fn hostile_input_is_rejected() {
    assert!(eval(&"(".repeat(400)).unwrap_err().contains("nested"));
    assert!(eval(&"-".repeat(400)).unwrap_err().contains("nested"));
    assert!(eval(&"1+".repeat(3000)).unwrap_err().contains("longer"));
    assert!(eval(&"1+".repeat(1000)).unwrap_err().contains("too long"));
    assert_eq!(eval(&format!("{}1", "x+".repeat(255))), Ok(766.0));
}

#[test]
fn slots_are_reported_once() {
    let ast = parse("x + x * wave.hp").unwrap();
    let resolve = |n: &str| Ok(Resolved::Slot(usize::from(n != "x")));
    assert_eq!(compile(&ast, &resolve).unwrap().slots(), &[0, 1]);
}
