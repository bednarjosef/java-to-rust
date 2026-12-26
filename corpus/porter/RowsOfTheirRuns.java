/** Runs that keep what they belong to under the name of the one thing that they ask it for. */
public class RowsOfTheirRuns {
    static final class Row {
        final int most;
        final int[] steps;

        Row(int most, int... steps) {
            this.most = most;
            this.steps = steps;
        }

        int most() {
            return most;
        }
    }

    static final class Burst {
        private final Row row;
        private final String name;

        Burst(String name, Row row) {
            this.name = name;
            this.row = row;
        }

        String name() {
            return name;
        }

        Row row() {
            return row;
        }
    }

    static final class BurstRun {
        /** The burst, whose row is all that is asked for. */
        private final Burst row;
        private int done;

        BurstRun(Burst row) {
            this.row = row;
        }

        boolean step() {
            int by = row.row().steps[done % row.row().steps.length];
            done += by;
            if (done > row.row().most()) {
                done = row.row().most() - done % 3;
                return false;
            }
            return true;
        }
    }

    public static void main(String[] args) {
        Burst[] all = {new Burst("short", new Row(7, 1, 2)), new Burst("long", new Row(40, 3, 5, 9))};
        for (Burst burst : all) {
            BurstRun run = new BurstRun(burst);
            BurstRun other = new BurstRun(burst);
            int turns = 0;
            while (run.step()) {
                turns++;
                other.step();
            }
            System.out.println(burst.name() + " " + turns + " " + run.done + " " + other.done);
        }
    }
}
