import java.util.ArrayList;
import java.util.List;

/** Most of the plans are for now, are not urgent, and have no note: a few say so themselves. */
public class PlansWithTheUsual {
    static final int NOW = 0;
    static final int SOON = 5;

    static final class Entry {
        final String what;
        final int at;
        final boolean urgent;
        final String by;
        final String note;
        int turns;

        Entry(String what, int at, boolean urgent, String by, String note) {
            this.what = what;
            this.at = at;
            this.urgent = urgent;
            this.by = by;
            this.note = note;
        }
    }

    static final class Board {
        private final List<Entry> entries = new ArrayList<>();
        private int clock;

        void plan(String what, int delay, boolean urgent, String by, String note) {
            int at = clock + delay;
            Entry entry = new Entry(what, at, urgent, by, note);
            if (urgent) {
                entries.add(0, entry);
            } else {
                entries.add(entry);
            }
        }

        int reach(int from, int steps, boolean round, int most) {
            int at = from;
            for (int i = 0; i < steps; i++) {
                at += round ? 3 : 1;
                if (at > most) {
                    at = round ? 0 : most;
                }
            }
            return at;
        }

        void run(int time) {
            clock = time;
            for (int i = 0; i < entries.size(); i++) {
                Entry entry = entries.get(i);
                if (entry.at > clock) {
                    continue;
                }
                entry.turns++;
                System.out.println(clock + " " + entry.what + " by " + entry.by
                        + (entry.urgent ? "!" : "") + (entry.note != null ? " (" + entry.note + ")" : ""));
                entries.remove(i);
                i--;
                after(entry);
            }
        }

        private void after(Entry entry) {
            switch (entry.what) {
                case "wash" -> plan("dry", NOW, false, entry.by, null);
                case "dry" -> plan("fold", NOW, false, entry.by, null);
                case "fold" -> plan("put away", SOON, false, entry.by, "top shelf");
                case "cook" -> {
                    plan("eat", NOW, false, "everyone", null);
                    plan("scrub", SOON, true, entry.by, null);
                }
                case "eat" -> plan("wipe", NOW, false, "nobody", null);
                default -> {
                }
            }
        }
    }

    public static void main(String[] args) {
        Board board = new Board();
        board.plan("wash", NOW, false, "ann", null);
        board.plan("cook", NOW, false, "ben", null);
        board.plan("shop", SOON, true, "ann", "milk");
        board.plan("sweep", NOW, false, "cid", null);
        board.run(1);
        board.run(6);
        board.plan("rest", NOW, false, "ann", null);
        board.run(12);
        System.out.println(board.reach(1, 4, false, 100));
        System.out.println(board.reach(2, 9, false, 100));
        System.out.println(board.reach(3, 2, true, 7));
        System.out.println(board.reach(board.clock, 5, false, 100));
        System.out.println(board.reach(args.length, 7, false, 100));
    }
}
