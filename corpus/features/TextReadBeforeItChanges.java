/** Texts that a call is given, or that are written, before something later in the same call changes them. */
public class TextReadBeforeItChanges {
    static class Line {
        String text;
        int changes;

        Line(String text) {
            this.text = text;
        }

        String grow() {
            text += "+";
            changes++;
            return text;
        }

        int size() {
            return text.length();
        }

        String both() {
            return join(text, grow()) + " " + size();
        }

        String part() {
            return join(text.substring(1), grow()) + " " + changes;
        }

        String quiet() {
            return join(text, "!") + size();
        }
    }

    static String join(String first, String second) {
        return first + "|" + second;
    }

    public static void main(String[] args) {
        Line line = new Line("abc");
        System.out.println(line.both());
        System.out.println(line.part());
        System.out.println(line.text + " " + line.grow() + " " + line.text);
        System.out.println(line.text.substring(2) + " " + line.grow());
        System.out.println(join(line.text, line.grow()) + " " + line.quiet());
        try {
            System.out.println(Integer.parseInt("é1"));
        } catch (NumberFormatException e) {
            // The message has the letter in it.
            String message = e.getMessage();
            System.out.println(message.length() + " " + message.substring(message.length() - 4));
        }
    }
}
