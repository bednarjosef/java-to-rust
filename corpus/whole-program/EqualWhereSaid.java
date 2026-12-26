import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

public class EqualWhereSaid {
    interface Entry {
        int tag();
    }

    static class Symbol implements Entry {
        final String name;
        Type type;
        Symbol owner;

        Symbol(String name, Symbol owner) {
            this.name = name;
            this.owner = owner;
        }

        @Override
        public int tag() {
            return 1;
        }

        @Override
        public String toString() {
            return owner == null ? name : owner + "." + name;
        }
    }

    static class Type implements Entry {
        Symbol symbol;
        int uses;

        Type(Symbol symbol) {
            this.symbol = symbol;
        }

        @Override
        public int tag() {
            return 2;
        }

        @Override
        public boolean equals(Object t) {
            return this == t;
        }

        @Override
        public int hashCode() {
            return super.hashCode();
        }

        @Override
        public String toString() {
            return "" + symbol;
        }
    }

    static class ArrayType extends Type {
        Type element;

        ArrayType(Type element, Symbol symbol) {
            super(symbol);
            this.element = element;
        }

        @Override
        public int tag() {
            return 3;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof ArrayType that && (this == that || element.equals(that.element));
        }

        @Override
        public int hashCode() {
            return 31 + element.hashCode();
        }

        @Override
        public String toString() {
            return element + "[]";
        }
    }

    static class Pool {
        final List<Entry> entries = new ArrayList<>();
        final Map<Symbol, Integer> places = new LinkedHashMap<>();
        final Set<Symbol> seen = new HashSet<>();
        final Map<Symbol, List<Type>> types = new HashMap<>();

        void add(Entry e) {
            entries.add(e);
            if (e instanceof Symbol s) {
                places.put(s, entries.size());
                if (!seen.add(s)) {
                    s.owner = null;
                }
            } else if (e instanceof Type t) {
                t.uses++;
                types.computeIfAbsent(t.symbol, s -> new ArrayList<>()).add(t);
            }
        }

        int same(Type t) {
            int n = 0;
            for (Entry e : entries) {
                if (e instanceof Type other && other.equals(t)) {
                    n++;
                }
            }
            return n;
        }
    }

    public static void main(String[] args) {
        Symbol root = new Symbol("root", null);
        Symbol a = new Symbol("a", root);
        Symbol b = new Symbol("a", root);
        Type ta = new Type(a);
        Type tb = new Type(b);
        a.type = ta;
        b.type = tb;
        Type[] all = {ta, tb, new Type(a), new ArrayType(ta, root), new ArrayType(ta, root), new ArrayType(tb, root)};
        Pool pool = new Pool();
        for (Symbol s : new Symbol[] {root, a, b}) {
            pool.add(s);
        }
        for (Type t : all) {
            pool.add(t);
        }
        pool.add(b);
        StringBuilder out = new StringBuilder();
        for (Type t : all) {
            out.append(t).append(' ').append(t.uses).append(' ').append(pool.same(t)).append(' ').append(t.symbol.type == t).append("; ");
        }
        System.out.println(out);
        System.out.println(pool.places + " " + pool.seen.size() + " " + pool.types.get(root).size() + " " + pool.types.get(a).size());
        System.out.println(pool.places.containsKey(new Symbol("a", root)) + " " + a + " " + b + " " + pool.entries.get(3).tag());
    }
}
