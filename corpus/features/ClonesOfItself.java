/** Objects that copy themselves with `super.clone()`, whose failure cannot happen. */
public class ClonesOfItself {
    static class Tags implements Cloneable {
        private int size;
        private String[] names = new String[2];
        private int changes;

        Tags add(String name) {
            if (size == names.length) {
                String[] more = new String[size * 2];
                System.arraycopy(names, 0, more, 0, size);
                names = more;
            }
            names[size++] = name;
            changes++;
            return this;
        }

        @Override
        public Tags clone() {
            Tags copy;
            try {
                copy = (Tags) super.clone();
            } catch (CloneNotSupportedException e) {
                throw new RuntimeException(e);
            }
            copy.size = size;
            copy.names = names.clone();
            copy.changes = 0;
            return copy;
        }

        void write(StringBuilder out) {
            for (int i = 0; i < size; i++) {
                out.append('#').append(names[i]).append(' ');
            }
            out.append(changes);
        }
    }

    static class Page implements Cloneable {
        private String title;
        private Tags tags = new Tags();

        Page(String title) {
            this.title = title;
        }

        @Override
        public Page clone() {
            try {
                Page copy = (Page) super.clone();
                copy.tags = tags.clone();
                return copy;
            } catch (CloneNotSupportedException e) {
                throw new AssertionError(e);
            }
        }

        @Override
        public String toString() {
            StringBuilder out = new StringBuilder(title).append(": ");
            tags.write(out);
            return out.toString();
        }
    }

    static class Unready extends RuntimeException {
        Unready(String what) {
            super(what);
        }
    }

    static int checked(Page page) {
        try {
            return page.title.length() + page.tags.size;
        } catch (Unready e) {
            System.out.println("not ready: " + e.getMessage());
            return -1;
        }
    }

    public static void main(String[] args) {
        Page first = new Page("first");
        first.tags.add("old").add("red");
        Page second = first.clone();
        second.title = "second";
        second.tags.add("new");
        first.tags.add("blue").add("round").add("late");
        System.out.println(first);
        System.out.println(second);
        System.out.println(checked(first) + " " + checked(second));
    }
}
