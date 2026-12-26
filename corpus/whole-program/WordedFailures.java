import java.util.List;

/** Exceptions that word their messages themselves, from what they are made with. */
public class WordedFailures {
    static class UnknownName extends IllegalArgumentException {
        private final String message;
        private final String text;
        private final String name;
        private final int position;

        UnknownName(String text, int position, int length) {
            this.text = text;
            this.name = cut(text, position, length);
            this.position = position;
            this.message = "unknown name '" + name + "' at " + position + " of '" + text + "'";
        }

        private static String cut(String text, int position, int length) {
            return text.substring(position, Math.min(text.length(), position + length));
        }

        @Override
        public String getMessage() {
            return message;
        }

        int position() {
            return position;
        }
    }

    static class Placed extends RuntimeException {
        private final int line;

        Placed(String message, int line) {
            super(message);
            this.line = line;
        }

        @Override
        public String getMessage() {
            return "line " + line + ": " + super.getMessage();
        }
    }

    static class Missing extends Placed {
        Missing(String what, int line) {
            super("missing " + what, line);
        }
    }

    static class Wrong extends RuntimeException {
        private final List<String> expected;
        private final String found;

        Wrong(List<String> expected, String found) {
            this.expected = expected;
            this.found = found;
        }

        @Override
        public String getMessage() {
            StringBuilder out = new StringBuilder("expected ");
            for (int i = 0; i < expected.size(); i++) {
                out.append(i == 0 ? "" : i == expected.size() - 1 ? " or " : ", ").append(expected.get(i));
            }
            if (found != null) {
                out.append(", found ").append(found);
            }
            return out.toString();
        }
    }

    static int value(String text, int line) {
        String word = text.trim();
        if (word.isEmpty()) {
            throw new Missing("a value", line);
        }
        if (word.startsWith("$")) {
            throw new UnknownName(text, text.indexOf('$'), 4);
        }
        if (word.equals(";")) {
            throw new Placed("nothing before the ;", line);
        }
        if (!Character.isDigit(word.charAt(0))) {
            throw new Wrong(List.of("a number", "a name", "a bracket"), line > 4 ? word : null);
        }
        return Integer.parseInt(word);
    }

    public static void main(String[] args) {
        String[] lines = {"12", "  ", "x $abcdef", " $a", ";", "?", "!", "7"};
        int sum = 0;
        for (int i = 0; i < lines.length; i++) {
            try {
                sum += value(lines[i], i + 1);
            } catch (Placed e) {
                System.out.println(e.getMessage() + " (" + e.line + ")");
            } catch (UnknownName e) {
                System.out.println(e.getMessage() + " (" + e.position() + ")");
            } catch (RuntimeException e) {
                System.out.println(e.getMessage());
            }
        }
        System.out.println(sum);
    }
}
