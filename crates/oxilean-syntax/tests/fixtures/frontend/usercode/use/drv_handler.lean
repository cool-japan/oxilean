-- W11 S4t entry 2: the importer's `deriving` clause runs the handler of Uc.Hd, which registers `tkH`.
import Uc.Hd
structure S where
  x : Nat
deriving HC
#check tkH
