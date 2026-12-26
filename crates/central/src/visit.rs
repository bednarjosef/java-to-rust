//! The walk over the tree of a Rust text, for all steps that look for something in it. It is used as
//! `syn::visit` is, and there is one of it in the program: a step says only what it does at the places
//! that it is about. With `syn::visit` itself, the compiler makes a walk over the whole language anew
//! for each of them, which was a quarter of all the functions in the program.

use syn::visit as whole;

/// The walk, which asks a step what to do at each place.
struct Walk<'v, 'a>(&'v mut dyn Visit<'a>);

/// What a default method hands on: the step that it is a method of.
pub trait Itself<'a> {
    fn itself(&mut self) -> &mut dyn Visit<'a>;
}

impl<'a, T: Visit<'a>> Itself<'a> for T {
    fn itself(&mut self) -> &mut dyn Visit<'a> {
        self
    }
}

macro_rules! places {
    ($($visit:ident: $node:ident,)*) => {
        pub trait Visit<'a>: Itself<'a> {
            $(fn $visit(&mut self, node: &'a syn::$node) {
                $visit(self.itself(), node);
            })*
        }

        $(pub fn $visit<'a>(v: &mut dyn Visit<'a>, node: &'a syn::$node) {
            whole::$visit(&mut Walk(v), node);
        })*

        impl<'a> whole::Visit<'a> for Walk<'_, 'a> {
            $(fn $visit(&mut self, node: &'a syn::$node) {
                self.0.$visit(node);
            })*
        }
    };
}

places! {
    visit_angle_bracketed_generic_arguments: AngleBracketedGenericArguments,
    visit_arm: Arm,
    visit_block: Block,
    visit_expr: Expr,
    visit_expr_assign: ExprAssign,
    visit_expr_binary: ExprBinary,
    visit_expr_block: ExprBlock,
    visit_expr_call: ExprCall,
    visit_expr_closure: ExprClosure,
    visit_expr_field: ExprField,
    visit_expr_for_loop: ExprForLoop,
    visit_expr_if: ExprIf,
    visit_expr_index: ExprIndex,
    visit_expr_let: ExprLet,
    visit_expr_loop: ExprLoop,
    visit_expr_match: ExprMatch,
    visit_expr_method_call: ExprMethodCall,
    visit_expr_paren: ExprParen,
    visit_expr_path: ExprPath,
    visit_expr_reference: ExprReference,
    visit_expr_return: ExprReturn,
    visit_expr_struct: ExprStruct,
    visit_expr_try: ExprTry,
    visit_expr_unary: ExprUnary,
    visit_expr_while: ExprWhile,
    visit_field_pat: FieldPat,
    visit_field_value: FieldValue,
    visit_file: File,
    visit_impl_item: ImplItem,
    visit_impl_item_const: ImplItemConst,
    visit_impl_item_fn: ImplItemFn,
    visit_item: Item,
    visit_item_const: ItemConst,
    visit_item_fn: ItemFn,
    visit_item_impl: ItemImpl,
    visit_item_static: ItemStatic,
    visit_item_struct: ItemStruct,
    visit_lifetime: Lifetime,
    visit_local: Local,
    visit_macro: Macro,
    visit_member: Member,
    visit_pat: Pat,
    visit_pat_ident: PatIdent,
    visit_pat_struct: PatStruct,
    visit_path: Path,
    visit_path_segment: PathSegment,
    visit_signature: Signature,
    visit_stmt: Stmt,
    visit_trait_item_fn: TraitItemFn,
    visit_type: Type,
    visit_type_reference: TypeReference,
}
