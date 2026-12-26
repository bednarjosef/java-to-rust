import java.util.*;

public class StatesOfTheirOwner {
    record Event(String kind, String value) {}

    interface Production {
        Event produce();
    }

    static class Scanner {
        private final String[] words;
        private int at = 0;

        Scanner(String text) { words = text.split(" "); }

        boolean done() { return at >= words.length; }
        String peek() { return words[at]; }
        String next() { return words[at++]; }
    }

    static class Parser {
        private final Scanner scanner;
        private final ArrayDeque<Production> states = new ArrayDeque<>();
        private Production state;
        private int depth = 0;

        Parser(String text) {
            scanner = new Scanner(text);
            state = new Start();
        }

        Event next() {
            if (state == null) return null;
            return state.produce();
        }

        private class Start implements Production {
            public Event produce() {
                state = new Item();
                states.push(new End());
                return new Event("start", "");
            }
        }

        private class Item implements Production {
            public Event produce() {
                if (scanner.done()) {
                    state = states.pop();
                    return state.produce();
                }
                String word = scanner.next();
                if (word.equals("(")) {
                    depth++;
                    state = new List(depth, word.length());
                    return new Event("open", "" + depth);
                }
                return new Event("word", word);
            }
        }

        private class List implements Production {
            private final int level;
            private int items;

            List(int level, int items) {
                this.level = level;
                this.items = items;
            }

            public Event produce() {
                if (scanner.done() || scanner.peek().equals(")")) {
                    if (!scanner.done()) scanner.next();
                    depth--;
                    state = states.isEmpty() || level == 1 ? new Item() : states.pop();
                    return new Event("close", level + " with " + (items - 1));
                }
                items++;
                String word = scanner.next();
                if (word.equals("(")) {
                    depth++;
                    states.push(this);
                    state = new List(depth, 1);
                    return new Event("open", "" + depth);
                }
                return new Event("item", word);
            }
        }

        private class End implements Production {
            public Event produce() {
                state = null;
                return new Event("end", "" + depth);
            }
        }
    }

    public static void main(String[] args) {
        for (String text : new String[] {"a b", "a ( b c ( d ) e ) f", "( ( x ) y"}) {
            Parser parser = new Parser(text);
            StringBuilder out = new StringBuilder();
            for (Event e = parser.next(); e != null; e = parser.next()) {
                out.append(e.kind()).append(e.value().isEmpty() ? "" : ":" + e.value()).append(' ');
            }
            System.out.println(out.toString().trim());
        }
    }
}
