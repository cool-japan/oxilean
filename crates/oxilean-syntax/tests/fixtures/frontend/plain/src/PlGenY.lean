-- Namespaces only the declarations of syntax commands register.
declare_syntax_cat foocat
namespace A
syntax (name := _root_.X.y) "zza" : term
end A
