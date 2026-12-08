import Lean
namespace V
scoped notation "vq" => 7
end V
open V in with_weak_namespace X def a1 := vq
def a2 := X.a1
with_weak_namespace Y open V in def b1 := vq
def b2 := vq
with_weak_namespace Z scoped notation "zq" => 3
def c0 := zq
open Z in def c1 := zq
open V in with_weak_namespace W scoped notation "wq" => vq
namespace W
def d1 := wq
end W
def d2 := wq
with_weak_namespace V def e1 := vq
open V in with_weak_namespace V def e2 := vq
