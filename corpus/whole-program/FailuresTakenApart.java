import java.util.*;

/** An expression parser whose failures say where they are. */
public class FailuresTakenApart {
    enum TokenType { NUMBER, IDENT, OP, LPAREN, RPAREN, EOF }

    static final class Token {
        final TokenType type;
        final String text;
        final int pos;
        Token(TokenType type, String text, int pos) { this.type = type; this.text = text; this.pos = pos; }
        @Override public String toString() { return type + "(" + text + ")@" + pos; }
    }

    static class ParseException extends Exception {
        final int pos;
        ParseException(String message, int pos) { super(message); this.pos = pos; }
    }

    static class Lexer implements Iterator<Token> {
        private final String src;
        private int pos = 0;
        private boolean done;
        Lexer(String src) { this.src = src; }
        @Override public boolean hasNext() { return !done; }
        @Override public Token next() {
            while (pos < src.length() && Character.isWhitespace(src.charAt(pos))) pos++;
            if (pos >= src.length()) { done = true; return new Token(TokenType.EOF, "", pos); }
            char c = src.charAt(pos);
            int start = pos;
            if (Character.isDigit(c)) {
                while (pos < src.length() && (Character.isDigit(src.charAt(pos)) || src.charAt(pos) == '.')) pos++;
                return new Token(TokenType.NUMBER, src.substring(start, pos), start);
            }
            if (Character.isLetter(c)) {
                while (pos < src.length() && Character.isLetterOrDigit(src.charAt(pos))) pos++;
                return new Token(TokenType.IDENT, src.substring(start, pos), start);
            }
            pos++;
            switch (c) {
                case '(': return new Token(TokenType.LPAREN, "(", start);
                case ')': return new Token(TokenType.RPAREN, ")", start);
                default: return new Token(TokenType.OP, String.valueOf(c), start);
            }
        }
    }

    interface Visitor<R> {
        R visitNum(Num n);
        R visitVar(Var v);
        R visitBin(Bin b);
        R visitNeg(Neg n);
    }

    static abstract class Expr { abstract <R> R accept(Visitor<R> v); }
    static class Num extends Expr {
        final double value;
        Num(double value) { this.value = value; }
        <R> R accept(Visitor<R> v) { return v.visitNum(this); }
    }
    static class Var extends Expr {
        final String name;
        Var(String name) { this.name = name; }
        <R> R accept(Visitor<R> v) { return v.visitVar(this); }
    }
    static class Neg extends Expr {
        final Expr inner;
        Neg(Expr inner) { this.inner = inner; }
        <R> R accept(Visitor<R> v) { return v.visitNeg(this); }
    }
    static class Bin extends Expr {
        final char op; final Expr left, right;
        Bin(char op, Expr left, Expr right) { this.op = op; this.left = left; this.right = right; }
        <R> R accept(Visitor<R> v) { return v.visitBin(this); }
    }

    static class Parser {
        private final List<Token> tokens = new ArrayList<>();
        private int at;
        Parser(String src) {
            Lexer lx = new Lexer(src);
            while (lx.hasNext()) tokens.add(lx.next());
        }
        private Token peek() { return tokens.get(at); }
        private Token advance() { return tokens.get(at++); }
        private static int prec(String op) {
            return switch (op) {
                case "+", "-" -> 1;
                case "*", "/", "%" -> 2;
                case "^" -> 3;
                default -> -1;
            };
        }
        Expr parse() throws ParseException {
            Expr e = expr(0);
            if (peek().type != TokenType.EOF) throw new ParseException("unexpected " + peek(), peek().pos);
            return e;
        }
        private Expr expr(int min) throws ParseException {
            Expr left = unary();
            while (peek().type == TokenType.OP && prec(peek().text) >= min && prec(peek().text) > 0) {
                Token op = advance();
                int p = prec(op.text);
                Expr right = expr(op.text.equals("^") ? p : p + 1);
                left = new Bin(op.text.charAt(0), left, right);
            }
            return left;
        }
        private Expr unary() throws ParseException {
            Token t = advance();
            switch (t.type) {
                case NUMBER: return new Num(Double.parseDouble(t.text));
                case IDENT: return new Var(t.text);
                case LPAREN: {
                    Expr e = expr(0);
                    if (advance().type != TokenType.RPAREN) throw new ParseException("expected )", t.pos);
                    return e;
                }
                case OP:
                    if (t.text.equals("-")) return new Neg(unary());
                default:
                    throw new ParseException("unexpected " + t, t.pos);
            }
        }
    }

    static class Eval implements Visitor<Double> {
        private final Map<String, Double> env;
        Eval(Map<String, Double> env) { this.env = env; }
        public Double visitNum(Num n) { return n.value; }
        public Double visitVar(Var v) {
            Double d = env.get(v.name);
            if (d == null) throw new IllegalStateException("undefined " + v.name);
            return d;
        }
        public Double visitNeg(Neg n) { return -n.inner.accept(this); }
        public Double visitBin(Bin b) {
            double l = b.left.accept(this), r = b.right.accept(this);
            switch (b.op) {
                case '+': return l + r;
                case '-': return l - r;
                case '*': return l * r;
                case '/': return l / r;
                case '%': return l % r;
                case '^': return Math.pow(l, r);
                default: throw new AssertionError(b.op);
            }
        }
    }

    static class Show implements Visitor<String> {
        public String visitNum(Num n) { return n.value == Math.floor(n.value) ? String.valueOf((long) n.value) : String.valueOf(n.value); }
        public String visitVar(Var v) { return v.name; }
        public String visitNeg(Neg n) { return "-" + n.inner.accept(this); }
        public String visitBin(Bin b) { return "(" + b.left.accept(this) + " " + b.op + " " + b.right.accept(this) + ")"; }
    }

    public static void main(String[] args) {
        Map<String, Double> env = new HashMap<>();
        env.put("x", 3.0);
        env.put("pi", 3.25);
        for (String s : new String[] { "1 + 2 * 3", "(1 + 2) * -x", "2 ^ 3 ^ 2", "10 % 4 / 2", "y + 1", "1 + * 2", "(1 + 2" , "pi * x ^ 2"}) {
            try {
                Expr e = new Parser(s).parse();
                System.out.println(e.accept(new Show()) + " = " + e.accept(new Eval(env)));
            } catch (ParseException e) {
                System.out.println("error at " + e.pos + ": " + e.getMessage());
            } catch (IllegalStateException e) {
                System.out.println("failed: " + e.getMessage());
            }
        }
    }
}
