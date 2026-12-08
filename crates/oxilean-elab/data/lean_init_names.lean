import Lean
open Lean Elab Command

#eval show CommandElabM Unit from do
  let env ← getEnv
  let mut out : Array String := #[]
  for (n, _) in env.constants.toList do
    if n.isInternal then continue
    if isPrivateName n then continue
    -- only names coming from Init (the prelude every file has without imports)
    match env.getModuleIdxFor? n with
    | some idx =>
      let m := env.header.moduleNames[idx.toNat]!
      if (`Init).isPrefixOf m then out := out.push n.toString
    | none => pure ()
  let sorted := out.qsort (· < ·)
  IO.FS.writeFile "init_names.txt" (String.intercalate "\n" sorted.toList ++ "\n")
  IO.println s!"{sorted.size}"
