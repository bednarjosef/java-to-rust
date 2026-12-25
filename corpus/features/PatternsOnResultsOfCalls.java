// `instanceof` patterns whose subject is the result of a call: in conditions with more tests
// after them, negated, in loops, and in a returned value. The call runs once for each test.
public class PatternsOnResultsOfCalls {
    sealed interface Expr permits Num, Add {}

    record Num(int value) implements Expr {}

    record Add(Expr left, Expr right) implements Expr {}

    static class Level {
        int id = 3;
    }

    static class Server extends Level {
        int rules = 4;
    }

    private final Level[] levels = {new Level(), new Server(), null};
    private int asked;

    Level level(int i) {
        asked++;
        return levels[i];
    }

    boolean busy(int i, int k) {
        if (level(i) instanceof Server s && k > 2 && s.rules > k) {
            return true;
        }
        if (!(level(i) instanceof Server t)) {
            return false;
        }
        return t.rules + t.id > 6 + k;
    }

    boolean strict(int i) {
        return level(i) instanceof Server s && s.rules == 4;
    }

    int rules(int i) {
        return level(i) instanceof Server s ? s.rules : -1;
    }

    static Expr rightmost(Expr e) {
        if (e instanceof Add last) {
            while (last.right() instanceof Add next) {
                last = next;
            }
            return last.right();
        }
        return e;
    }

    public static void main(String[] args) {
        PatternsOnResultsOfCalls p = new PatternsOnResultsOfCalls();
        for (int i = 0; i < 3; i++) {
            System.out.println(i + ": " + p.busy(i, 3) + " " + p.busy(i, 0) + " " + p.strict(i) + " " + p.rules(i));
        }
        System.out.println("asked " + p.asked + " times");
        Expr e = new Add(new Num(1), new Add(new Num(2), new Num(3)));
        System.out.println(rightmost(e) + " " + rightmost(new Num(8)));
    }
}
