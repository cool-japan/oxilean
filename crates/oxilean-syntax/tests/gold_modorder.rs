//! **The module order** ([`oxilean_syntax::module::import_modules`]) against the order Lean
//! printed for sample files.
//!
//! `OXILEAN_MODORDER_ROOT` holds `allroots.graph.txt` (every module of the corpus environment
//! with the imports its `.olean` records: `G <module> is_module=<b> <import>:<all>:<exported>:<meta> …`)
//! and `files/*.txt` (for one file each: `HDR <key> is_module=<b> modules=<n>` and the modules
//! in Lean's order, `M <i> <module>`). The file's own imports come from its gold header
//! (`OXILEAN_GOLD_ROOT`), through [`oxilean_syntax::module::header_imports`].
//!
//! * `module_order_equals_lean` (`#[ignore]`): every sample file's order equals Lean's (samples
//!   whose Lean run failed with an `ERR` line are listed before and left out).

mod gold;

use gold::reader::GoldFile;
use gold::table::{Gate, Table};
use oxilean_syntax::module::{header_imports, import_modules, ImportLine, OLeanLevel};
use oxilean_syntax::name::Name;

#[test]
#[ignore = "reads the module graph and the gold dump"]
fn module_order_equals_lean() {
    let root = gold::dir_var(gold::ENV_MODORDER_ROOT);
    let gold_root = gold::gold_root();
    let graph_path = root.join("allroots.graph.txt");
    let graph = gold::read_module_graph(
        &std::fs::read_to_string(&graph_path)
            .unwrap_or_else(|e| panic!("{}: {e}", graph_path.display())),
    );
    let out = gold::out_dir("w8d-state");
    let mut gate = Gate::start(&out, "module-order");
    let mut rows = Table::create(
        &out,
        "module-order-files",
        &["file", "lean", "ours", "equal", "first_diff"],
    );
    let mut entries: Vec<std::path::PathBuf> = std::fs::read_dir(root.join("files"))
        .expect("files/")
        .map(|e| e.expect("an entry").path())
        .collect();
    entries.sort();
    // Before the comparison, by a rule on Lean's output: a sample whose run printed an `ERR`
    // line (its import failed in that run: `unknown module prefix`) holds no order.
    let no_order: Vec<String> = entries
        .iter()
        .filter(|p| {
            std::fs::read_to_string(p)
                .unwrap_or_default()
                .lines()
                .any(|l| l.starts_with("ERR "))
        })
        .map(|p| p.display().to_string())
        .collect();
    let list = gold::table::write_list(&out, "module-order-no-order", &no_order);
    gate.exceptions(
        &list,
        no_order.len(),
        "Lean's run printed ERR (import failed), no order",
    );
    entries.retain(|p| !no_order.contains(&p.display().to_string()));
    let (mut files, mut equal) = (0u64, 0u64);
    for path in entries {
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let key = text
            .lines()
            .find_map(|l| l.strip_prefix("HDR "))
            .and_then(|l| l.split(' ').next())
            .expect("a HDR line")
            .to_owned();
        let lean: Vec<String> = text
            .lines()
            .filter_map(|l| l.strip_prefix("M "))
            .map(|l| l.split_once(' ').expect("M <i> <module>").1.to_owned())
            .collect();
        let gold_path = gold_root.join(format!("{}.jsonl", key.trim_end_matches(".lean")));
        let header = GoldFile::open(&gold_root, &gold_path).header;
        let lines: Vec<ImportLine> = header
            .imports
            .iter()
            .map(|i| ImportLine {
                module: Name::from_display(&i.module).expect("a module name"),
                public: i.public,
                meta: i.meta,
                all: i.all,
            })
            .collect();
        let imports = header_imports(header.is_module, header.is_prelude(), &lines);
        let order = import_modules(&graph, &imports, OLeanLevel::of_header(header.is_module));
        let ours: Vec<String> = order
            .modules()
            .iter()
            .map(|m| m.module.to_string())
            .collect();
        files += 1;
        let same = ours == lean;
        if same {
            equal += 1;
        } else {
            gate.sample(format!(
                "{key}: lean {} modules, ours {}",
                lean.len(),
                ours.len()
            ));
        }
        let first_diff = lean
            .iter()
            .zip(ours.iter())
            .position(|(a, b)| a != b)
            .map_or(String::new(), |i| i.to_string());
        rows.row(&[
            key,
            lean.len().to_string(),
            ours.len().to_string(),
            same.to_string(),
            first_diff,
        ]);
    }
    gate.pin("files", 45, files);
    gate.expect("files whose module order equals Lean's", files, equal);
    gate.finish();
}
