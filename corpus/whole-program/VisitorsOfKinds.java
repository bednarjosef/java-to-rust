import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** A small language: visitors that give values, and one that gives nothing, over the same nodes. */
public class VisitorsOfKinds {
    interface Visitor<R> {
        R visitNumber(Number number);

        R visitName(Name name);

        R visitAssign(Assign assign);

        R visitSum(Sum sum);
    }

    abstract static class Expr {
        abstract <R> R accept(Visitor<R> visitor);
    }

    static class Number extends Expr {
        final double value;

        Number(double value) {
            this.value = value;
        }

        @Override
        <R> R accept(Visitor<R> visitor) {
            return visitor.visitNumber(this);
        }
    }

    static class Name extends Expr {
        final Word word;

        Name(Word word) {
            this.word = word;
        }

        @Override
        <R> R accept(Visitor<R> visitor) {
            return visitor.visitName(this);
        }
    }

    static class Assign extends Expr {
        final Word word;
        final Expr value;

        Assign(Word word, Expr value) {
            this.word = word;
            this.value = value;
        }

        @Override
        <R> R accept(Visitor<R> visitor) {
            return visitor.visitAssign(this);
        }
    }

    static class Sum extends Expr {
        final Expr left;
        final Expr right;

        Sum(Expr left, Expr right) {
            this.left = left;
            this.right = right;
        }

        @Override
        <R> R accept(Visitor<R> visitor) {
            return visitor.visitSum(this);
        }
    }

    static class Word {
        final String text;
        final int line;

        Word(String text, int line) {
            this.text = text;
            this.line = line;
        }
    }

    static class Failure extends RuntimeException {
        final Word word;

        Failure(Word word, String message) {
            super(message);
            this.word = word;
        }
    }

    /** Runs a tree. */
    static class Runner implements Visitor<Object> {
        final List<Map<String, Object>> scopes = new ArrayList<>();
        final Map<Expr, Integer> depths = new HashMap<>();

        Runner() {
            scopes.add(new HashMap<>());
            scopes.add(new HashMap<>());
        }

        Object run(Expr e) {
            return e.accept(this);
        }

        void resolve(Expr e, int depth) {
            depths.put(e, depth);
        }

        private Map<String, Object> scope(Expr e) {
            Integer depth = depths.get(e);
            return scopes.get(depth == null ? 0 : depth);
        }

        @Override
        public Object visitNumber(Number number) {
            return number.value;
        }

        @Override
        public Object visitName(Name name) {
            Map<String, Object> scope = scope(name);
            if (!scope.containsKey(name.word.text)) {
                throw new Failure(name.word, "no value for " + name.word.text);
            }
            return scope.get(name.word.text);
        }

        @Override
        public Object visitAssign(Assign assign) {
            Object value = run(assign.value);
            scope(assign).put(assign.word.text, value);
            return value;
        }

        @Override
        public Object visitSum(Sum sum) {
            Object left = run(sum.left);
            Object right = run(sum.right);
            if (left instanceof Double && right instanceof Double) {
                return (double) left + (double) right;
            }
            return left + " and " + right;
        }
    }

    /** Says at which depth each name is. */
    static class Resolver implements Visitor<Void> {
        final Runner runner;
        final int depth;
        int seen;

        Resolver(Runner runner, int depth) {
            this.runner = runner;
            this.depth = depth;
        }

        @Override
        public Void visitNumber(Number number) {
            return null;
        }

        @Override
        public Void visitName(Name name) {
            seen++;
            runner.resolve(name, depth);
            return null;
        }

        @Override
        public Void visitAssign(Assign assign) {
            seen++;
            assign.value.accept(this);
            runner.resolve(assign, depth);
            return null;
        }

        @Override
        public Void visitSum(Sum sum) {
            sum.left.accept(this);
            sum.right.accept(this);
            return null;
        }
    }

    public static void main(String[] args) {
        Runner runner = new Runner();
        Expr four = new Assign(new Word("a", 1), new Sum(new Number(1.5), new Number(2.5)));
        Expr more = new Sum(new Name(new Word("a", 2)), new Number(3));
        Resolver resolver = new Resolver(runner, 1);
        four.accept(resolver);
        more.accept(resolver);
        System.out.println(resolver.seen + " names");
        System.out.println(runner.run(four));
        System.out.println(runner.run(more));
        Expr other = new Assign(new Word("a", 3), new Number(20));
        System.out.println(runner.run(other));
        System.out.println(runner.run(more) + ", " + runner.scopes.get(0).get("a"));
        try {
            runner.run(new Sum(new Number(1), new Name(new Word("b", 4))));
        } catch (Failure f) {
            System.out.println("line " + f.word.line + ": " + f.getMessage());
        }
    }
}
