import Lean
open Lean Elab
syntax (name := zzk) "zzcmdq" : command
syntax (name := zztk) "zzt " Lean.Parser.Term.letrec : term
@[macro zztk] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 1 (fun a => Syntax.modifyArg a 1 (fun b => Syntax.modifyArg b 0 (fun c => Syntax.modifyArg c 0 (fun d => Syntax.modifyArg d 1 (fun e => Syntax.modifyArg e 0 (fun f => Syntax.modifyArg f 1 (fun g => Syntax.modifyArg g 0 (fun h => Syntax.modifyArg h 1 (fun i => Syntax.setKind i `Lean.Parser.Attr.macro)))))))))) `Lean.Parser.Term.noImplicitLambda)
def zzuse : Nat := zzt let rec @[export zzk] f : Macro := fun _ => `(syntax "zzmid1" : term); 1
zzcmdq
example (zzmid1 : Nat) : Nat := zzmid1
