//! What `csv.…` and `xlsx.…` are written as (checked in `types/sheets.rs`). A
//! whole file is read or a workbook written in a worker, `W("SH", [op, …])`;
//! `csv.write` and `csv.open` run where they are called. A shape named as
//! the second argument goes as its fields: `[["price","n",0], …]`.

use super::*;

impl Gen {
    /// A shape's fields as the runtime checks each cell against them: "s" text, "n" a number,
    /// "b" yes or no, "t" a moment (`time`), "j" anything; and whether it may be empty.
    fn row_spec(&self, name: &str) -> Option<String> {
        let fields = self.shape_tys.get(name)?;
        let all: Vec<String> = fields
            .iter()
            .map(|(k, t)| {
                let (t, optional) = match t {
                    Ty::Opt(t) => (&**t, 1),
                    t => (t, 0),
                };
                let kind = match t {
                    Ty::Name(n, _) => match n.as_str() {
                        "string" | "id" => "s",
                        "number" | "int" => "n",
                        "bool" => "b",
                        "time" => "t",
                        _ => "j",
                    },
                    _ => "j",
                };
                format!("[{},\"{kind}\",{optional}]", crate::diag::json_str(k))
            })
            .collect();
        Some(format!("[{}]", all.join(",")))
    }

    pub(super) fn sheets_call(&mut self, ns: &str, m: &str, args: &[Expr]) -> String {
        let op = match (ns, m) {
            ("csv", "read") => 0,
            ("csv", "records") => 1,
            ("csv", "write") => 2,
            ("csv", "open") => 3,
            ("xlsx", "sheets") => 4,
            ("xlsx", "rows") => 5,
            ("xlsx", "records") => 6,
            ("xlsx", "read") => 7,
            ("xlsx", "write") => 8,
            // (A method these lack is the type checker's to report.)
            _ => return "0".into(),
        };
        self.u("SH");
        self.batteries.insert(if ns == "xlsx" { "xlsx" } else { "csv" });
        // The shape a typed read names, where the call takes one.
        let typed = matches!(op, 1 | 3 | 6);
        let mut parts: Vec<String> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            if i == 1 && typed {
                if let Expr::Id(n, _) = a {
                    if self.lookup(n).is_none() {
                        // (A name that is no shape is the checker's to report, H280.)
                        parts.push(self.row_spec(n).unwrap_or_else(|| "0".into()));
                        continue;
                    }
                }
                // No shape: its place is held, and this is the choices.
                parts.push("0".into());
            }
            parts.push(self.expr(a));
        }
        let a = parts.join(",");
        match op {
            2 => format!("SH(2,{a})"),
            3 => self.wait(format!("SH(3,{a})")),
            _ => {
                self.off_used = true;
                // Bytes made right here go to the worker moved, not copied.
                let moved = if args.first().is_some_and(|x| self.made_here(x)) { ",[1]" } else { "" };
                let k = self.token(moved.is_empty());
                self.wait(format!("W(\"SH\",[{op},{a}]{moved}{k})"))
            }
        }
    }
}
