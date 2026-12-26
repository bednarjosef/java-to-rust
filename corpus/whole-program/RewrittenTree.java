import java.util.ArrayList;
import java.util.List;

public class RewrittenTree {
    static abstract class Node {
        abstract void accept(Visitor v);
    }

    static abstract class Expr extends Node {
    }

    static class Num extends Expr {
        final int value;

        Num(int value) {
            this.value = value;
        }

        void accept(Visitor v) {
            v.visitNum(this);
        }

        public String toString() {
            return "" + value;
        }
    }

    static class Sum extends Expr {
        Expr left;
        Expr right;

        Sum(Expr left, Expr right) {
            this.left = left;
            this.right = right;
        }

        void accept(Visitor v) {
            v.visitSum(this);
        }

        public String toString() {
            return "(" + left + " + " + right + ")";
        }
    }

    static abstract class Statement extends Node {
    }

    static class Print extends Statement {
        Expr what;

        Print(Expr what) {
            this.what = what;
        }

        void accept(Visitor v) {
            v.visitPrint(this);
        }

        public String toString() {
            return "print " + what + ";";
        }
    }

    static class Block extends Statement {
        List<Statement> all;

        Block(List<Statement> all) {
            this.all = all;
        }

        void accept(Visitor v) {
            v.visitBlock(this);
        }

        public String toString() {
            StringBuilder out = new StringBuilder("{");
            for (Statement s : all) {
                out.append(' ').append(s);
            }
            return out + " }";
        }
    }

    interface Visitor {
        void visitNum(Num n);

        void visitSum(Sum s);

        void visitPrint(Print p);

        void visitBlock(Block b);
    }

    static class Translator implements Visitor {
        protected Node result;

        @SuppressWarnings("unchecked")
        <T extends Node> T translate(T node) {
            if (node == null) {
                return null;
            }
            node.accept(this);
            Node found = result;
            result = null;
            return (T) found;
        }

        <T extends Node> List<T> translate(List<T> nodes) {
            List<T> out = new ArrayList<>();
            for (T n : nodes) {
                T made = translate(n);
                if (made != null) {
                    out.add(made);
                }
            }
            return out;
        }

        public void visitNum(Num n) {
            result = n;
        }

        public void visitSum(Sum s) {
            s.left = translate(s.left);
            s.right = translate(s.right);
            result = s;
        }

        public void visitPrint(Print p) {
            p.what = translate(p.what);
            result = p;
        }

        public void visitBlock(Block b) {
            b.all = translate(b.all);
            result = b;
        }
    }

    static class Folder extends Translator {
        int folded;

        public void visitSum(Sum s) {
            super.visitSum(s);
            if (s.left instanceof Num && s.right instanceof Num) {
                folded++;
                result = new Num(((Num) s.left).value + ((Num) s.right).value);
            }
        }
    }

    static class Cleaner extends Translator {
        public void visitBlock(Block b) {
            super.visitBlock(b);
            if (b.all.isEmpty()) {
                result = null;
            } else if (b.all.size() == 1) {
                result = b.all.get(0);
            }
        }
    }

    static Block block(Statement... all) {
        List<Statement> list = new ArrayList<>();
        for (Statement s : all) {
            list.add(s);
        }
        return new Block(list);
    }

    public static void main(String[] args) {
        Block program = block(
            new Print(new Sum(new Num(1), new Sum(new Num(2), new Num(3)))),
            block(block(), new Print(new Num(7))),
            block(new Print(new Num(8)), block(block())));
        System.out.println(program);
        Folder folder = new Folder();
        Statement folded = folder.translate(program);
        System.out.println(folded + " " + folder.folded);
        Statement clean = new Cleaner().translate(folded);
        System.out.println(clean);
        Print first = new Folder().translate(new Print(new Sum(new Num(20), new Num(22))));
        System.out.println(first.what);
        System.out.println(new Cleaner().translate(block(block())) == null);
    }
}
