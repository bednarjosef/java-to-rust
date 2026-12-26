/** Iterators of the program's own: asked in loops, once, and without asking whether there is one. */
public class AskedForTheNext {
    interface Steps {
        boolean hasNext();

        String next();
    }

    /** The parts of a line between commas. */
    static final class Parts implements Steps {
        private final String line;
        private int at;

        Parts(String line) {
            this.line = line;
        }

        @Override
        public boolean hasNext() {
            return at < line.length();
        }

        @Override
        public String next() {
            if (!hasNext()) {
                throw new java.util.NoSuchElementException();
            }
            int end = line.indexOf(',', at);
            if (end < 0) {
                end = line.length();
            }
            String part = line.substring(at, end);
            at = end + 1;
            return part;
        }
    }

    /** What another one gives, in capitals. */
    static final class Loud implements Steps {
        private final Steps of;

        Loud(Steps of) {
            this.of = of;
        }

        @Override
        public boolean hasNext() {
            return of.hasNext();
        }

        @Override
        public String next() {
            return of.next().toUpperCase();
        }
    }

    /** Numbers of which some are missing. */
    static final class Rows {
        private final int[] rows;
        private int at;

        Rows(int... rows) {
            this.rows = rows;
        }

        boolean hasNext() {
            return at < rows.length;
        }

        Integer next() {
            int row = rows[at++];
            return row < 0 ? null : row;
        }
    }

    static String all(Steps steps) {
        StringBuilder out = new StringBuilder();
        while (steps.hasNext()) {
            String part = steps.next();
            if (part.isEmpty()) {
                continue;
            }
            out.append('<').append(part).append('>');
        }
        return out.toString();
    }

    static String first(Steps steps) {
        if (steps.hasNext()) {
            return steps.next();
        }
        return "none";
    }

    static int letters(Steps steps) {
        int letters = 0;
        while (steps.hasNext()) {
            letters += steps.next().length();
        }
        return letters;
    }

    public static void main(String[] args) {
        System.out.println(all(new Parts("a,b,,c")));
        System.out.println(all(new Loud(new Parts("one,two"))));
        System.out.println(first(new Parts("")) + " " + first(new Loud(new Parts("x,y"))));
        System.out.println(letters(new Parts("some,letters")));
        Parts parts = new Parts("name,value,rest");
        String name = parts.next();
        String value = parts.next();
        System.out.println(name + "=" + value + " " + all(parts));
        Rows rows = new Rows(3, -1, 5);
        int missing = 0;
        while (rows.hasNext()) {
            Integer row = rows.next();
            if (row == null) {
                missing++;
            } else {
                System.out.println("row " + row);
            }
        }
        System.out.println(missing + " missing");
    }
}
