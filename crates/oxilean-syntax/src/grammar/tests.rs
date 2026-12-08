//! Unit tests of the `grammar` module: the record types on small inputs, and a check that the
//! compile interface can be implemented with the information algebra.

use super::*;
use crate::name::Name;
use crate::parser::{FirstTokens, ParserInfo};
use std::collections::BTreeMap;
use std::sync::Arc;

fn n(text: &str) -> Name {
    Name::dotted(text)
}

/// One line per record kind (the same shapes as the documentation examples, compact).
const LINES: &str = r#"{"type":"header","format":2,"lean_version":"4.37.0-rc1","env":"core","imports":["Lean","Lake"],"modules":3,"categories":1,"aliases":1,"roots":1,"token_count":2,"seconds":{"dump":0.5,"import":1.5},"stats":{"defs":1,"parsers":1,"fallbacks":{"count":0,"samples":[]},"uncovered_kinds":[],"unlisted_lean_parser_fn_users":[]}}
{"type":"category","name":"term","behavior":"default","origin":"builtin","decl":"Lean.Parser.Category.term","module":"Init.Notation","scope":"global","new_here":true,"kinds":1,"leading_table_entries":1,"leading_any":0,"trailing_table_entries":0,"trailing_any":0,"reg_index":0}
{"type":"root","name":"Lean.Parser.Module.header","role":"module header","first_tokens":{"k":"unknown"},"tokens":["import"],"module":"Lean.Parser.Module.Syntax","package":"lean4","file":"Lean/Parser/Module/Syntax.lean","line":26,"end_line":29}
{"type":"parser","cat":"term","decl":"Lean.Parser.Term.ident","leading":true,"prio":1000,"first_tokens":{"k":"tokens","toks":["ident"]},"filed":"tokens","tokens":[],"origin":"builtin","scope":"global","reg_module":"Lean.Parser.Term","reg_decl":"Lean.Parser.Term._regBuiltin_ident","reg_index":7,"module":"Lean.Parser.Term","package":"lean4","file":"Lean/Parser/Term.lean","line":10,"end_line":10,"refs":["Lean.Parser.andthen","Lean.Parser.checkPrec","Lean.Parser.ident"],"tree_form":"expr","tree":{"t":"prim","name":"Lean.Parser.andthen","args":[{"t":"prim","name":"Lean.Parser.checkPrec","args":[{"t":"nat","v":1024,"sym":"Lean.Parser.maxPrec"}]},{"t":"ref","name":"Lean.Parser.ident"}]}}
{"type":"def","name":"Lean.Parser.symbol","form":"expr","params":[{"i":0,"name":"sym","parser":false,"type":"String"}],"body":{"t":"prim","name":"Lean.Parser.tokenWithAntiquot","args":[{"t":"prim","name":"Lean.Parser.symbolNoAntiquot","args":[{"t":"param","i":0,"name":"sym"}]}]},"refs":["Lean.Parser.symbolNoAntiquot","Lean.Parser.tokenWithAntiquot"],"module":"Lean.Parser.Basic","package":"lean4","file":"Lean/Parser/Basic.lean","line":1834,"end_line":1835}
{"type":"alias","alias":"orelse","arity":2,"decl":"Lean.Parser.orelse","decl_module":"Lean.Parser.Basic","kind":"Lean.Parser.orelse","stack_size":1,"auto_group_args":true,"new_here":true}
{"type":"const","name":"Lean.Parser.Term.binderIdent","module":"Lean.Parser.Term","ty":"Lean.Parser.Parser"}
{"type":"namespaces","module":"Init.Prelude","names":["Nat","Nat.«term_+_»",["a.b","x✝"]]}
{"type":"mapping","name":"Mathlib.Tactic.Superscript.Mapping.subscript","module":"Mathlib.Util.Superscript","to_special":[["0","₀"]],"to_normal":[["₀","0"]]}
"#;

#[test]
fn every_record_kind_round_trips() {
    let records: Vec<Record> = Record::read_lines(LINES)
        .collect::<Result<_, _>>()
        .expect("all lines are records");
    let kinds: Vec<&str> = records.iter().map(Record::type_name).collect();
    assert_eq!(
        kinds,
        [
            "header",
            "category",
            "root",
            "parser",
            "def",
            "alias",
            "const",
            "namespaces",
            "mapping"
        ]
    );
    for (record, line) in records.iter().zip(LINES.lines()) {
        let written = record.to_json_line().expect("a record can be written");
        let reread = Record::from_json_line(&written).expect("what was written can be read");
        assert_eq!(&reread, record);
        let original: serde_json::Value = serde_json::from_str(line).expect("the line is JSON");
        let again: serde_json::Value = serde_json::from_str(&written).expect("the output is JSON");
        assert_eq!(
            again,
            original,
            "nothing is lost or added for {}",
            record.type_name()
        );
    }
    // A name that `Name.toString` cannot express is an array of components.
    let Record::Namespaces(namespaces) = &records[7] else {
        panic!("the eighth record is `namespaces`")
    };
    assert_eq!(
        namespaces.names[2],
        Name::mk_str(&Name::mk_simple("a.b"), "x✝")
    );
    assert_eq!(namespaces.names[1].to_string(), "Nat.«term_+_»");
}

#[test]
fn errors_carry_the_line() {
    let text = "{\"type\":\"const\",\"name\":\"a\",\"module\":\"M\",\"ty\":\"Lean.ParserDescr\"}\n\n{\"type\":\"nope\"}\n";
    let results: Vec<_> = Record::read_lines(text).collect();
    assert_eq!(results.len(), 2, "blank lines are skipped");
    assert!(matches!(&results[0], Ok(Record::Const(c)) if c.is_descr() && c.is_leading()));
    let error = results[1]
        .as_ref()
        .expect_err("an unknown record type is an error");
    assert_eq!(error.line, 3);
    assert!(error.to_string().starts_with("grammar dump, line 3: "));
}

#[test]
fn v1_shapes_load() {
    // `null` where v2 omits; no `format`; `if` with a textual condition; an `expr` leaf.
    let line = r#"{"type":"parser","cat":"tactic","decl":"Lean.Parser.Tactic.nestedTactic","kind":null,"leading":true,"lhs_prec":null,"prec":null,"prio":1000,"first_tokens":{"k":"optTokens","toks":["("]},"filed":"tokens","tokens":[],"origin":"builtin","scope":"global","ns":null,"reg_module":"M","module":"M","package":"lean4","file":"M.lean","line":1,"end_line":1,"refs":[],"tree_form":"expr","tree":{"t":"if","cond":"inline = true","uses":[{"t":"param","i":0,"name":"inline"}],"then":{"t":"prim","name":"Lean.Parser.skip","args":[]},"else":{"t":"prim","name":"Lean.Parser.withResultOf","args":[{"t":"ref","name":"p"},{"t":"expr","pp":"fun stx => stx","type":"Lean.Syntax → Lean.Syntax"}]}}}"#;
    let Record::Parser(parser) = Record::from_json_line(line).expect("a v1 parser record") else {
        panic!("a parser record")
    };
    assert!(parser.kind.is_none() && parser.ns.is_none() && parser.reg_index.is_none());
    let Tree::Expr(ExprTree::If {
        on,
        cond,
        uses,
        otherwise,
        ..
    }) = &parser.tree
    else {
        panic!("an `if` tree")
    };
    assert!(on.is_none() && cond.as_deref() == Some("inline = true") && uses.len() == 1);
    assert!(
        matches!(&**otherwise, ExprTree::Prim { args, .. } if matches!(&args[1], ExprTree::Expr { .. }))
    );
    let first = FirstTokens::from(&parser.first_tokens);
    assert_eq!(first.to_string(), "?[(]");
    assert_eq!(FirstTokensRecord::from(&first), parser.first_tokens);
    // A per-file stub.
    let stub = r#"{"type":"def","name":"Mathlib.Tactic.subscriptTerm","form":"descr","tree":null,"line":null,"error":"x","refs":[],"trailing":false,"module":"M","package":"mathlib","file":"M.lean"}"#;
    let Record::Def(def) = Record::from_json_line(stub).expect("a stub") else {
        panic!("a def record")
    };
    assert_eq!(def.body(), DefBody::Unavailable);
    let opaque = r#"{"type":"def","name":"p","form":"opaque","reason":"r","type_pp":"Parser","module":"M","package":"lean4","file":"M.lean","line":1,"end_line":2}"#;
    let Record::Def(def) = Record::from_json_line(opaque).expect("an opaque def") else {
        panic!("a def record")
    };
    assert_eq!(def.body(), DefBody::Opaque);
}

#[test]
fn v2_leaves() {
    let json = r#"{"t":"prim","name":"Lean.Parser.withForbiddens","args":[
        {"t":"strs","v":["do","invariant"]},{"t":"int","v":-1},{"t":"char","v":"`"},
        {"t":"strAppend","args":[{"t":"trimAscii","arg":{"t":"param","i":1,"name":"sep"}},{"t":"str","v":"*"}]},
        {"t":"mapping","name":"Mathlib.Tactic.Superscript.Mapping.superscript"},
        {"t":"native","id":"Lean.Parser.many1Unbox#0","type":"Lean.Syntax → Lean.Syntax","pp":"fun stx => stx"},
        {"t":"opt_str"},{"t":"opt_nat","v":3},{"t":"bool","v":true,"sym":"Bool.true"},
        {"t":"lam","vars":["x"],"body":{"t":"apply","fn":{"t":"var","name":"x"},"args":[]}},
        {"t":"call","name":"f","args":[],"partial":true,"arity":2},{"t":"opaque","name":"g","args":[]}]}"#;
    let tree: ExprTree = serde_json::from_str(json).expect("a tree with every v2 leaf");
    let ExprTree::Prim { args, partial, .. } = &tree else {
        panic!("a prim node")
    };
    assert_eq!((args.len(), *partial), (12, false));
    assert!(
        matches!(&args[1], ExprTree::Int { v: -1, .. })
            && matches!(&args[2], ExprTree::Char { v: '`', .. })
    );
    assert!(
        matches!(&args[6], ExprTree::OptStr { v: None })
            && matches!(&args[7], ExprTree::OptNat { v: Some(3) })
    );
    assert!(matches!(
        &args[10],
        ExprTree::Call {
            partial: true,
            arity: Some(2),
            ..
        }
    ));
    let written = serde_json::to_value(&tree).expect("a tree can be written");
    let original: serde_json::Value = serde_json::from_str(json).expect("JSON");
    assert_eq!(written, original);
}

#[test]
fn tables() {
    let table =
        TsvTable::parse("token\tmodule\n!\tInit.Notation\n\n!=\tInit.Core\n").expect("a table");
    assert_eq!(table.columns, TOKENS_COLUMNS);
    assert_eq!((table.rows.len(), table.column("module")), (2, Some(1)));
    assert_eq!(table.rows[1], ["!=", "Init.Core"]);
    assert_eq!(
        TsvTable::parse("a\tb\nx\n").expect_err("a short row").line,
        2
    );
    assert!(TsvTable::parse("").is_err());
    assert_eq!(
        (
            PRIMITIVES_COLUMNS.len(),
            OPAQUE_COLUMNS.len(),
            CATEGORIES_COLUMNS.len()
        ),
        (7, 9, 18)
    );
    assert_eq!(FORMAT_VERSION, 2);
}

/// The information algebra for four natives: enough to show that the interface carries a
/// grammar to first tokens without any parser function.
struct InfoAlgebra;

impl ParserAlgebra for InfoAlgebra {
    type Parser = ParserInfo;

    fn native_arity(&self, name: &Name) -> Option<usize> {
        match name.to_string().as_str() {
            "Lean.Parser.andthen" | "Lean.Parser.orelse" => Some(2),
            "Lean.Parser.symbolNoAntiquot" | "Lean.Parser.tokenWithAntiquot" => Some(1),
            _ => None,
        }
    }

    fn apply_native(
        &self,
        name: &Name,
        args: &[Value<ParserInfo>],
    ) -> Result<Value<ParserInfo>, CompileError> {
        let expected = self
            .native_arity(name)
            .ok_or_else(|| CompileError::UnknownNative(name.to_string()))?;
        if args.len() != expected {
            return Err(CompileError::Arity {
                name: name.clone(),
                expected,
                found: args.len(),
            });
        }
        let info = match name.to_string().as_str() {
            "Lean.Parser.andthen" => {
                ParserInfo::andthen(args[0].as_parser()?, args[1].as_parser()?)
            }
            "Lean.Parser.orelse" => ParserInfo::orelse(args[0].as_parser()?, args[1].as_parser()?),
            "Lean.Parser.symbolNoAntiquot" => {
                ParserInfo::symbol(crate::token::classes::trim_ascii(args[0].as_str()?))
            }
            _ => args[0].as_parser()?.clone(),
        };
        Ok(Value::Parser(info))
    }

    fn has_native_fn(&self, _id: &str) -> bool {
        false
    }
}

struct Records(BTreeMap<Name, ConstDef>);

impl ConstSource for Records {
    fn const_def(&self, name: &Name) -> Option<ConstDef> {
        self.0
            .get(name)
            .cloned()
            .or_else(|| InfoAlgebra.native_arity(name).map(|_| ConstDef::Native))
    }
    fn alias(&self, alias: &Name) -> Option<AliasDef> {
        (alias == &n("andthen")).then(|| AliasDef {
            decl: n("Lean.Parser.andthen"),
            arity: 2,
            value: None,
        })
    }
    fn is_category(&self, cat: &Name) -> bool {
        cat == &n("term")
    }
    fn mapping(&self, _name: &Name) -> Option<Arc<MappingRecord>> {
        None
    }
    fn leading(&self, _name: &Name) -> Option<bool> {
        None
    }
}

/// The part of the compiler this test needs: `prim`, `call`, `param`, `str`.
fn eval(
    consts: &Records,
    tree: &ExprTree,
    args: &[Value<ParserInfo>],
) -> Result<Value<ParserInfo>, CompileError> {
    match tree {
        ExprTree::Str { v, .. } => Ok(Value::Str(Arc::from(v.as_str()))),
        ExprTree::Param { i, name } => args
            .get(*i as usize)
            .cloned()
            .ok_or_else(|| CompileError::Unbound(format!("parameter {name}"))),
        ExprTree::Prim {
            name, args: sub, ..
        }
        | ExprTree::Call {
            name, args: sub, ..
        } => {
            let values = sub
                .iter()
                .map(|t| eval(consts, t, args))
                .collect::<Result<Vec<_>, _>>()?;
            match consts
                .const_def(name)
                .ok_or_else(|| CompileError::UnknownConstant(name.clone()))?
            {
                ConstDef::Native => InfoAlgebra.apply_native(name, &values),
                ConstDef::Expr { body, .. } => {
                    eval(consts, &body, &values).map_err(|error| CompileError::In {
                        name: name.clone(),
                        error: Box::new(error),
                    })
                }
                ConstDef::Descr { .. } | ConstDef::Unavailable(_) => {
                    Err(CompileError::Unavailable(name.clone()))
                }
            }
        }
        other => Err(CompileError::Unbound(format!("{other:?}"))),
    }
}

#[test]
fn the_interface_carries_first_tokens() {
    let mut records = BTreeMap::new();
    for record in Record::read_lines(LINES).flatten() {
        if let Record::Def(def) = record {
            if let DefBody::Expr { params, body } = def.body() {
                records.insert(
                    def.name.clone(),
                    ConstDef::Expr {
                        params: Arc::from(params),
                        body: Arc::new(body.clone()),
                    },
                );
            }
        }
    }
    let consts = Records(records);
    let tree: ExprTree = serde_json::from_str(
        r#"{"t":"prim","name":"Lean.Parser.andthen","args":[
            {"t":"call","name":"Lean.Parser.symbol","args":[{"t":"str","v":"fun "}]},
            {"t":"call","name":"Lean.Parser.symbol","args":[{"t":"str","v":" => "}]}]}"#,
    )
    .expect("a tree");
    let info = eval(&consts, &tree, &[])
        .and_then(|value| value.as_parser().cloned())
        .expect("an information");
    assert_eq!(info.first_tokens, FirstTokens::single("fun"));
    assert_eq!(
        info.tokens()
            .iter()
            .map(|t| t.to_string())
            .collect::<Vec<_>>(),
        ["fun", "=>"]
    );
    // Errors say where.
    let bad: ExprTree =
        serde_json::from_str(r#"{"t":"call","name":"Lean.Parser.symbol","args":[]}"#)
            .expect("a tree");
    let error = eval(&consts, &bad, &[]).expect_err("the parameter has no argument");
    assert_eq!(
        error.to_string(),
        "in 'Lean.Parser.symbol': unbound parameter sym"
    );
    let unknown: ExprTree =
        serde_json::from_str(r#"{"t":"prim","name":"Lean.Parser.many","args":[]}"#)
            .expect("a tree");
    assert_eq!(
        eval(&consts, &unknown, &[]).expect_err("no such native"),
        CompileError::UnknownConstant(n("Lean.Parser.many"))
    );
    assert!(
        consts.is_category(&n("term"))
            && consts.alias(&n("andthen")).is_some()
            && consts.mapping(&n("m")).is_none()
    );
    assert!(!InfoAlgebra.has_native_fn("x"));
    assert_eq!(
        Value::<ParserInfo>::Nat(3)
            .as_str()
            .expect_err("not a string")
            .to_string(),
        "expected a string, found a natural number"
    );
    assert_eq!(
        format!("{:?}", Value::<ParserInfo>::Name(n("a.b"))),
        "Name(a.b)"
    );
    assert!(
        Value::<ParserInfo>::Bool(true).as_bool().is_ok_and(|b| b)
            && Value::<ParserInfo>::Nat(2).as_nat() == Ok(2)
    );
    assert!(Value::<ParserInfo>::Name(n("k")).as_name().is_ok());
}
