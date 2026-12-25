/** Objects that get their first values from a method that is called after each `new`. */
public class BegunRightAway {
    static class Tape {
        final StringBuilder text;
        int marks;

        Tape(String first) {
            text = new StringBuilder(first);
        }

        Tape mark(char c) {
            text.append(c);
            marks++;
            return this;
        }
    }

    /** Begun after every `new`: the tape is always there. */
    static class Player {
        private Tape tape;
        private int[] volume;

        void start() {
            tape = new Tape("|");
            volume = new int[2];
            volume[1] = 7;
        }

        String play(int times) {
            for (int i = 0; i < times; i++) {
                tape.mark('*');
            }
            volume[0] += tape.marks;
            return tape.text + " " + volume[0] + " " + volume[1];
        }
    }

    /** Begun with a value, after either of two constructors. */
    static class Counter {
        private String name;
        private int[] seen;
        private final int step;

        Counter() {
            this(1);
        }

        Counter(int step) {
            this.step = step;
        }

        void begin(String name, int size) {
            this.name = name;
            seen = new int[size];
        }

        int count(int at) {
            seen[at] += step;
            return seen[at];
        }
    }

    /** One of these is used before it is begun. */
    static class Late {
        private String word;

        void begin() {
            word = "begun";
        }

        String word() {
            return word == null ? "not yet" : word;
        }
    }

    /** Begun twice: the second time takes back what happened between. */
    static class Again {
        private int[] values;

        void begin() {
            values = new int[] {1, 2, 3};
        }

        int next() {
            return values[0]++;
        }
    }

    static class Failing {
        private final int limit;
        private int[] room;

        Failing(int limit) {
            this.limit = limit;
        }

        void begin() {
            if (limit < 0) {
                throw new IllegalArgumentException("no room for " + limit);
            }
            room = new int[limit];
        }

        int room() {
            return room == null ? -1 : room.length;
        }
    }

    public static void main(String[] args) {
        Player player = new Player();
        player.start();
        System.out.println(player.play(3));
        player = new Player();
        player.start();
        System.out.println(player.play(1) + ", " + player.play(1));

        Counter counter = new Counter(5);
        counter.begin("fives", 2);
        counter.count(1);
        System.out.println(counter.name + " " + counter.count(1) + " " + counter.count(0));
        String name = "ones";
        for (int size = 1; size <= 2; size++) {
            Counter ones = new Counter(1);
            ones.begin(name, size);
            System.out.println(ones.name + " " + ones.count(size - 1));
        }

        Late early = new Late();
        System.out.println(early.word());
        early.begin();
        Late late = new Late();
        late.begin();
        System.out.println(early.word() + " " + late.word());

        Again again = new Again();
        again.begin();
        again.next();
        System.out.println(again.next());
        again.begin();
        System.out.println(again.next());

        Failing failing = new Failing(2);
        failing.begin();
        try {
            failing = new Failing(-3);
            failing.begin();
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage() + ", with room for " + failing.room());
        }
    }
}
