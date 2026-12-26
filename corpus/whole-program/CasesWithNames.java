import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;

/** Signs of a sum, each of a kind that has a number with a name, are put in the order of their steps. */
public class CasesWithNames {
    static final int NUMBER = 1;
    static final int SIGN = 2;
    static final int OPEN = 1 << 2;
    static final int CLOSE = OPEN + 1;
    static final char PLUS = '+';
    static final char TIMES = '*';
    static final String HELP = "help";
    private static final int NEVER_MADE = 9;

    static final class Token {
        final int kind;
        final String text;

        Token(int kind, String text) {
            this.kind = kind;
            this.text = text;
        }

        int level() {
            switch (text.charAt(0)) {
                case TIMES:
                case '/':
                    return 2;
                case PLUS:
                    return 1;
                default:
                    return 0;
            }
        }
    }

    static int kindOf(String text) {
        if (text.equals("(")) {
            return OPEN;
        }
        if (text.equals(")")) {
            return CLOSE;
        }
        return Character.isDigit(text.charAt(0)) ? NUMBER : SIGN;
    }

    static List<Token> inOrder(String sum) {
        Deque<Token> open = new ArrayDeque<>();
        List<Token> out = new ArrayList<>();
        for (String text : sum.split(" ")) {
            Token token = new Token(kindOf(text), text);
            switch (token.kind) {
                case NUMBER:
                    out.add(token);
                    break;
                case OPEN:
                    open.push(token);
                    break;
                case SIGN:
                    while (!open.isEmpty() && open.peek().kind == SIGN && open.peek().level() >= token.level()) {
                        out.add(open.pop());
                    }
                    open.push(token);
                    break;
                case CLOSE:
                    while (open.peek().kind != OPEN) {
                        out.add(open.pop());
                    }
                    open.pop();
                    break;
                case NEVER_MADE:
                    throw new IllegalStateException("nobody makes one: " + text);
                default:
                    throw new IllegalArgumentException("unknown: " + text);
            }
        }
        while (!open.isEmpty()) {
            out.add(open.pop());
        }
        return out;
    }

    static int value(List<Token> all) {
        java.util.Stack<Integer> stack = new java.util.Stack<>();
        for (Token t : all) {
            if (t.kind == NUMBER) {
                stack.push(Integer.parseInt(t.text));
                continue;
            }
            int b = stack.pop();
            int a = stack.pop();
            stack.push(t.text.equals("*") ? a * b : t.text.equals("/") ? a / b : a + b);
        }
        return !stack.empty() && stack.peek() > 0 ? stack.peek() : 0;
    }

    static String answer(String word) {
        return switch (word) {
            case HELP -> "say a sum";
            case "bye" -> "good bye";
            default -> {
                StringBuilder steps = new StringBuilder();
                List<Token> all = inOrder(word);
                for (Token t : all) {
                    steps.append(t.text).append(' ');
                }
                yield steps + "= " + value(all);
            }
        };
    }

    public static void main(String[] args) {
        for (String word : new String[] {"help", "1 + 2 * 3", "( 1 + 2 ) * 3 + 8 / 4", "bye"}) {
            System.out.println(answer(word));
        }
    }
}
