/** Formats that a method writes out only if there is room, where texts of objects make more room. */
public class FormatsBehindTests {
    static final class Notes {
        private final String[] all;
        private int size;

        Notes(int room) {
            this.all = new String[room];
        }

        boolean canAdd() {
            return size < all.length;
        }

        void add(String note) {
            all[size++] = note;
        }

        String drop() {
            return size == 0 ? "nothing" : all[--size];
        }

        @Override
        public String toString() {
            return drop() + " of " + (size + 1);
        }
    }

    static class Checker {
        protected final Notes notes;

        Checker(Notes notes) {
            this.notes = notes;
        }

        Notes notes() {
            return notes;
        }

        void error(String message, Object... values) {
            Notes notes = notes();
            if (notes.canAdd()) {
                notes.add(String.format(message, values));
            }
        }
    }

    static final class Words extends Checker {
        Words(Notes notes) {
            super(notes);
        }

        void check(String text) {
            int at = 0;
            for (String word : text.split(" ")) {
                if (word.isEmpty()) {
                    error("Two spaces at %d", at);
                } else if (Character.isUpperCase(word.charAt(0))) {
                    error("The word <%s> at %d starts with [%s]", word, at, word.charAt(0));
                }
                at += word.length() + 1;
            }
        }
    }

    static String show(String format, Object... values) {
        return "(" + String.format(format, values) + ")";
    }

    public static void main(String[] args) {
        Notes notes = new Notes(3);
        Words words = new Words(notes);
        words.check("an apple  or A Pear");
        words.check("One more Time");
        System.out.println(show("%s", notes));
        words.check("Again");
        System.out.println(show("%s, %s", notes, notes));
        System.out.println(notes.drop() + " " + notes.canAdd());
        Checker checker = new Checker(notes);
        for (int i = 0; i < 4; i++) {
            checker.error("%d", i);
        }
        System.out.println(notes.size + " " + notes.drop());
    }
}
