-- `do` programs in monad stacks: StateM, ReaderT over IO, StateT over ReaderT.

def tick : StateM Nat Unit :=
  modify (· + 1)

def countdown (n : Nat) : StateM Nat (List Nat) := do
  let mut out := []
  for _ in [0:n] do
    tick
    let s ← get
    out := s :: out
  return out.reverse

structure Config where
  verbose : Bool
  name : String

def greet : ReaderT Config IO Unit := do
  let cfg ← read
  if cfg.verbose then
    IO.println s!"hello, {cfg.name}"

def labelled (x : Nat) : StateT Nat (ReaderT String Id) String := do
  let pfx ← read
  let n ← get
  set (n + x)
  return s!"{pfx}{n}"

theorem tick_run : tick.run 0 = ((), 1) := by
  rfl
