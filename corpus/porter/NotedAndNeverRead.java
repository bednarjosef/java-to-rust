import java.util.ArrayList;
import java.util.List;

/** Steps note what they do in a list that goes on from method to method, and nothing looks at it. */
public class NotedAndNeverRead {
    static final class Door {
        private final List<String> calls = new ArrayList<>();
        private boolean open;

        void turn(int at) {
            calls.add("turn at " + at);
            open = !open;
            latch(calls, at);
        }

        private void latch(List<String> notes, int at) {
            notes.add(open ? "open" : "shut");
            if (at > 2) {
                notes.add("late");
            }
        }
    }

    private int left = 7;

    private int next(String what) {
        left -= what.length();
        return left;
    }

    /** What works a note out can do something, too. */
    static int run(NotedAndNeverRead game, List<Integer> notes, int n) {
        notes.add(game.next("ab"));
        for (int i = 0; i < n; i++) {
            notes.add(i);
        }
        return finish(notes, n);
    }

    static int finish(List<Integer> notes, int n) {
        notes.clear();
        notes.add(n);
        return n * 2;
    }

    /** One caller looks at what was noted. */
    static void count(List<Integer> seen, int n) {
        for (int i = n; i > 0; i /= 2) {
            seen.add(i);
        }
    }

    static List<String> told(List<String> texts, String name) {
        texts.add(name + "!");
        return texts;
    }

    public static void main(String[] args) {
        Door door = new Door();
        for (int i = 0; i < 5; i++) {
            door.turn(i);
        }
        System.out.println(door.open);
        NotedAndNeverRead game = new NotedAndNeverRead();
        System.out.println(run(game, new ArrayList<>(), 3) + " " + game.left);
        List<Integer> unseen = new ArrayList<>();
        count(unseen, 9);
        List<Integer> seen = new ArrayList<>();
        count(seen, 20);
        System.out.println(seen);
        List<String> kept = new ArrayList<>();
        told(kept, "gate");
        List<String> same = told(kept, "wall");
        System.out.println(same);
    }
}
