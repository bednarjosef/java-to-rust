import java.util.function.IntPredicate;
import java.util.function.IntSupplier;
import java.util.function.IntUnaryOperator;

/** Rules that statics hold: nothing of them runs before somebody calls them. */
public class RulesInStatics {
    static class Rule {
        static final IntPredicate LOUD = n -> {
            System.out.println("asked for " + n);
            return n > 2;
        };
        static final IntUnaryOperator NEXT = Rule::next;

        final String name;

        Rule(String name) {
            this.name = name;
        }

        static int next(int n) {
            System.out.println("after " + n);
            return n + 1;
        }

        boolean holds(int n) {
            return LOUD.test(n);
        }
    }

    static class Named extends Rule {
        Named(String name) {
            super("named " + name);
        }

        int twice(int n) {
            return NEXT.applyAsInt(NEXT.applyAsInt(n));
        }
    }

    /** This one is called where the class begins. */
    static class Count {
        static final IntSupplier FIRST = () -> {
            System.out.println("counting");
            return 7;
        };
        static int from = FIRST.getAsInt();
    }

    static String text(String said) {
        System.out.println("said " + said);
        return said;
    }

    public static void main(String[] args) {
        Named rule = new Named(text("one"));
        System.out.println(rule.name + " " + rule.holds(3) + " " + rule.holds(2) + " " + rule.twice(4));
        System.out.println("before");
        System.out.println(Count.from);
        Count.from++;
        System.out.println(Count.from);
    }
}
