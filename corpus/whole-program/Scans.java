import java.util.*;
public class Scans {
    enum Kind { BANG, BANG_EQUAL, EQUAL, EQUAL_EQUAL, WORD, END }
    record Token(Kind kind, String text, Object value) {}
    static class Scanner {
        final String source; final List<Token> tokens = new ArrayList<>(); int start, current;
        Scanner(String source) { this.source = source; }
        List<Token> scan() {
            while (!isAtEnd()) { start = current; one(); }
            tokens.add(new Token(Kind.END, "", null));
            return tokens;
        }
        void one() {
            char c = advance();
            switch (c) {
                case '!': add(match('=') ? Kind.BANG_EQUAL : Kind.BANG); break;
                case '=': add(match('=') ? Kind.EQUAL_EQUAL : Kind.EQUAL); break;
                case ' ': break;
                default:
                    if (Character.isLetter(c)) { while (Character.isLetter(peek())) advance(); add(Kind.WORD, source.substring(start, current).length()); }
                    else failed = true;
            }
        }
        void add(Kind k) { add(k, null); }
        void add(Kind k, Object value) { tokens.add(new Token(k, source.substring(start, current), value)); }
        boolean match(char expected) {
            if (isAtEnd()) return false;
            if (source.charAt(current) != expected) return false;
            current++;
            return true;
        }
        char peek() { return isAtEnd() ? '\0' : source.charAt(current); }
        char advance() { return source.charAt(current++); }
        boolean isAtEnd() { return current >= source.length(); }
    }
    static boolean failed;
    static abstract class Stmt { abstract int run(Map<String, Integer> env); }
    static class Set extends Stmt { final String name; final int to; Set(String name, int to) { this.name = name; this.to = to; } int run(Map<String, Integer> env) { env.put(name, to); return 1; } }
    static class Block extends Stmt { final List<Stmt> all; Block(List<Stmt> all) { this.all = all; } int run(Map<String, Integer> env) { int n = 0; for (Stmt s : all) n += go(s, env); return n; } }
    static class If extends Stmt { final Stmt then, other; If(Stmt then, Stmt other) { this.then = then; this.other = other; } int run(Map<String, Integer> env) { return env.size() > 1 ? go(then, env) : other == null ? 0 : go(other, env); } }
    static int go(Stmt s, Map<String, Integer> env) { return s.run(env); }
    static Stmt parse(List<Token> tokens, int at) {
        Token t = tokens.get(at);
        if (t.kind() == Kind.WORD) return new Set(t.text(), at);
        return null;
    }
    static void resolve(List<Stmt> all) { for (Stmt s : all) resolve(s); }
    static int seen;
    static void resolve(Stmt s) { if (s instanceof Block b) resolve(b.all); else if (s instanceof If i) { resolve(i.then); resolve(i.other); } else seen++; }
    public static void main(String[] args) {
        String source = args.length > 0 ? args[0] : "a != b == ! cde = f";
        List<Token> tokens = new Scanner(source).scan();
        for (Token t : tokens) System.out.println(t.kind() + " " + t.text() + " " + t.value());
        List<Stmt> all = new ArrayList<>();
        for (int i = 0; i < tokens.size(); i++) all.add(parse(tokens, i));
        resolve(all);
        Map<String, Integer> env = new TreeMap<>();
        List<Stmt> some = new ArrayList<>();
        for (Stmt s : all) if (s != null) some.add(s);
        some.add(new If(some.get(0), null));
        System.out.println(go(new Block(some), env) + " " + env + " " + seen + " " + failed);
    }
}
