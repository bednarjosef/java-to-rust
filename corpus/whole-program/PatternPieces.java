import java.util.ArrayList;
import java.util.List;

/** Turns small patterns into the steps of a machine, piece by piece, and runs it. */
public class PatternPieces {
    enum Kind { LETTER, ANY, SEQUENCE, CHOICE, MAYBE, MANY, NOTHING }

    static class Pattern {
        final Kind kind;
        final String letters;
        final Pattern[] parts;

        Pattern(Kind kind, String letters, Pattern... parts) {
            this.kind = kind;
            this.letters = letters;
            this.parts = parts;
        }
    }

    static class Step {
        char letter;
        boolean any;
        boolean split;
        int next = -1;
        int other = -1;
    }

    /** A part of the machine: where it starts, and the open ends that the next one closes. */
    static class Piece {
        final int start;
        List<Integer> ends;

        Piece(int start) { this.start = start; }
    }

    static class Builder {
        final List<Step> steps = new ArrayList<>();
        private final Pattern whole;

        Builder(Pattern whole) { this.whole = whole; }

        private Piece step() {
            steps.add(new Step());
            Piece p = new Piece(steps.size() - 1);
            p.ends = new ArrayList<>();
            p.ends.add(p.start * 2);
            return p;
        }

        private void close(List<Integer> ends, int at) {
            for (int e : ends) {
                Step s = steps.get(e / 2);
                if (e % 2 == 0) s.next = at; else s.other = at;
            }
        }

        private Piece letter(char c) {
            Piece p = step();
            steps.get(p.start).letter = c;
            return p;
        }

        private Piece then(Piece a, Piece b) {
            close(a.ends, b.start);
            Piece p = new Piece(a.start);
            p.ends = b.ends;
            return p;
        }

        private Piece either(Piece a, Piece b) {
            Piece p = step();
            Step s = steps.get(p.start);
            s.split = true;
            s.next = a.start;
            s.other = b.start;
            p.ends = new ArrayList<>(a.ends);
            p.ends.addAll(b.ends);
            return p;
        }

        private Piece maybe(Piece a, boolean again) {
            Piece p = step();
            Step s = steps.get(p.start);
            s.split = true;
            s.next = a.start;
            if (again) {
                close(a.ends, p.start);
                p.ends = new ArrayList<>();
            } else {
                p.ends = new ArrayList<>(a.ends);
            }
            p.ends.add(p.start * 2 + 1);
            return p;
        }

        private Piece nothing() {
            Piece p = step();
            Step s = steps.get(p.start);
            s.split = true;
            return p;
        }

        Piece build(Pattern p) {
            switch (p.kind) {
                case NOTHING:
                    return nothing();
                case LETTER:
                    if (p.letters.length() == 0) {
                        return nothing();
                    } else {
                        Piece f = null;
                        for (char c : p.letters.toCharArray()) {
                            Piece f1 = letter(c);
                            f = (f == null) ? f1 : then(f, f1);
                        }
                        return f;
                    }
                case ANY: {
                    Piece f = step();
                    steps.get(f.start).any = true;
                    return f;
                }
                case MAYBE:
                    return maybe(build(p.parts[0]), false);
                case MANY:
                    return maybe(build(p.parts[0]), true);
                case SEQUENCE: {
                    if (p.parts.length == 0) return nothing();
                    Piece f = null;
                    for (Pattern part : p.parts) {
                        Piece f1 = build(part);
                        f = (f == null) ? f1 : then(f, f1);
                    }
                    return f;
                }
                case CHOICE: {
                    if (p.parts.length == 0) return nothing();
                    Piece f = null;
                    for (Pattern part : p.parts) {
                        Piece f1 = build(part);
                        f = (f == null) ? f1 : either(f, f1);
                    }
                    return f;
                }
                default:
                    throw new IllegalStateException("not a pattern: " + p.kind);
            }
        }

        int finish() {
            Piece p = build(whole);
            close(p.ends, steps.size());
            return p.start;
        }
    }

    static void add(List<Step> steps, List<Integer> now, int at) {
        if (now.contains(at)) return;
        if (at < steps.size() && steps.get(at).split) {
            Step s = steps.get(at);
            if (s.next >= 0) add(steps, now, s.next);
            if (s.other >= 0) add(steps, now, s.other);
        } else {
            now.add(at);
        }
    }

    static boolean matches(Pattern p, String text) {
        Builder b = new Builder(p);
        int start = b.finish();
        List<Integer> now = new ArrayList<>();
        add(b.steps, now, start);
        for (int i = 0; i < text.length(); i++) {
            List<Integer> next = new ArrayList<>();
            for (int at : now) {
                if (at == b.steps.size()) continue;
                Step s = b.steps.get(at);
                if (s.any || s.letter == text.charAt(i)) add(b.steps, next, s.next);
            }
            now = next;
        }
        return now.contains(b.steps.size());
    }

    static Pattern word(String s) { return new Pattern(Kind.LETTER, s); }

    public static void main(String[] args) {
        Pattern any = new Pattern(Kind.ANY, "");
        Pattern p = new Pattern(Kind.SEQUENCE, "",
            word("ab"),
            new Pattern(Kind.CHOICE, "", word("c"), word("de"), word("")),
            new Pattern(Kind.MANY, "", any),
            new Pattern(Kind.MAYBE, "", word("x")),
            word("z"));
        for (String s : new String[] {"abcz", "abdez", "abz", "abqqxz", "ab", "acz", ""}) {
            System.out.println("\"" + s + "\" " + matches(p, s));
        }
        System.out.println(matches(new Pattern(Kind.NOTHING, ""), ""));
        System.out.println(matches(new Pattern(Kind.SEQUENCE, ""), "a"));
    }
}
