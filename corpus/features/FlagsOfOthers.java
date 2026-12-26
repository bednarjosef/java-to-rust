// A class whose statics have values that never change, and that another class looks at while its own
// statics are worked out: they all have their values by then.
public class FlagsOfOthers {
    static class Flag {
        static int known = 1;
        static int block = 1 << 2;
        static int both = known | block;
    }

    static class Shape {
        final String name;
        final int flags;

        Shape(String name, int flags) {
            this.name = name;
            this.flags = flags;
            made++;
        }

        @Override
        public String toString() {
            return name + (flags == Flag.both ? " with both" : (flags & Flag.block) != 0 ? " in a block" : "");
        }
    }

    static int made;
    static final String FIRST = "first: " + new Shape("square", 4);
    static final String SECOND = "second: " + new Shape("circle", 5);
    static final String THIRD = "third: " + new Shape("line", 1);

    public static void main(String[] args) {
        System.out.println(SECOND + ", " + FIRST + ", " + THIRD);
        System.out.println(made + " " + Flag.both);
    }
}
