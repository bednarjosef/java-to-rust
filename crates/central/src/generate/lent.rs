//! Methods that run on an object of a pool itself, `fn is_alive(&self)`, and parameters that lend
//! one, `other: &Unit`. The place of the object, `UnitId`, goes along only where the method needs
//! it: to keep it, to compare it, or to find the object again after the world has changed.

use super::*;

impl Gen<'_> {
    /// Whether the methods of `group` take an object of the pooled `class` itself: the one they run
    /// on, or the one that the parameter `param` gives. They do until something in them asks for
    /// its place.
    pub fn by_loan(&self, class: &str, group: &MethodKey, param: Option<usize>) -> bool {
        self.pooled(class)
            && matches!(self.family(class).form, Form::Struct | Form::Flat)
            && !matches!(group.1.as_str(), "equals/1" | "hashCode/0" | "compareTo/1")
            && !self.d.by_place.contains(&(group.clone(), param))
            && !self.d.has(&Repair::Place(group.clone(), param))
    }

    /// Something needs the place of an object that was lent.
    pub fn need_place(&mut self, group: MethodKey, param: Option<usize>) {
        self.d.changed |= self.d.by_place.insert((group, param));
    }

    /// The parameters of a method that lend an object of a pool: an object that is always there.
    pub fn lent_param(&self, key: &MethodKey, group: &MethodKey, i: usize) -> bool {
        let m = &self.p.methods[key];
        let ty = self.f.locals[&(key.clone(), m.params[i].name.clone())];
        m.kind != MethodKind::Ctor
            && *key != self.p.entry
            && !self.f.null(ty)
            && !self.assigned_param(key, i)
            && matches!(self.f.shape(ty), Shape::Class(c) if self.by_loan(c, group, Some(i)))
    }

    fn assigned_param(&self, key: &MethodKey, i: usize) -> bool {
        let m = &self.p.methods[key];
        let mut assigned = false;
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, .. } = &e.kind {
                    assigned |= matches!(&target.kind, ExprKind::Local(n) if *n == m.params[i].name);
                }
            },
            &mut |_| {},
        );
        assigned
    }

    /// How an object that this method was lent is written, if `e` is one.
    pub fn lent_object(&mut self, e: &Expr, write: bool) -> Option<String> {
        match &unwrapped(e).kind {
            ExprKind::This if self.this == This::Borrowed && self.pooled(&self.this_class.clone()) => {
                if write {
                    self.d.changed |= self.d.mutable_self.insert(self.group.clone());
                }
                Some("self".into())
            }
            ExprKind::Local(n) => {
                let l = self.locals.get(n).filter(|l| l.object).cloned()?;
                if write {
                    self.need_place(self.group.clone(), l.param);
                }
                Some(l.rust)
            }
            _ => None,
        }
    }

    /// After a method is written: a loan of an object is one of the world, which then cannot
    /// change; and an object that changes lets nothing look at the world meanwhile.
    pub fn check_loans(&mut self, key: &MethodKey) {
        let group = self.group_of(key);
        let world = self.world_of(key);
        let m = &self.p.methods[key];
        let params: Vec<usize> = (0..m.params.len()).filter(|i| self.lent_param(key, &group, *i)).collect();
        if m.kind == MethodKind::Instance
            && self.by_loan(&key.0, &group, None)
            && (world == 2 || self.d.mutable_self.contains(&group) && (world == 1 || !params.is_empty()))
        {
            self.need_place(group.clone(), None);
        }
        if world == 2 {
            params.into_iter().for_each(|i| self.need_place(group.clone(), Some(i)));
        }
    }
}
