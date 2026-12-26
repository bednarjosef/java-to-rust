import java.util.*;

/** Objects that give themselves back when they are reset, each in a way of its own. */
public class TokensThatReset {
    static abstract class Token {
        int start;
        Token reset() { start = -1; return this; }
        abstract String text();
        static void reset(StringBuilder sb) { if (sb != null) sb.setLength(0); }
    }
    static class Doctype extends Token {
        final StringBuilder name = new StringBuilder();
        boolean force;
        @Override Token reset() { super.reset(); reset(name); force = false; return this; }
        @Override String text() { return "<!" + name + force + ">"; }
    }
    static abstract class Tag extends Token {
        String name = "";
        int attributes;
        @Override Tag reset() { super.reset(); name = ""; attributes = 0; return this; }
        Tag named(String n) { name = n; start = n.length(); return this; }
    }
    static class StartTag extends Tag {
        boolean closing;
        @Override Tag reset() { super.reset(); closing = true; return this; }
        @Override String text() { return "<" + name + attributes + closing + start + ">"; }
    }
    static class EndTag extends Tag {
        @Override String text() { return "</" + name + start + ">"; }
    }
    static class Characters extends Token {
        String data = "";
        @Override Token reset() { super.reset(); data = ""; return this; }
        @Override public String text() { return data; }
    }
    static class CData extends Characters {
        CData(String d) { data = d; }
        @Override public String text() { return "[" + super.text() + start + "]"; }
    }
    static class End extends Token {
        @Override Token reset() { super.reset(); return this; }
        @Override String text() { return "."; }
    }
    static class Builder {
        final StartTag start = new StartTag();
        final EndTag end = new EndTag();
        final Doctype doctype = new Doctype();
        final Characters characters = new Characters();
        Token current = new End();
        String process(String s) {
            Tag tag = s.startsWith("/") ? end : start;
            tag.reset();
            current = tag.named(s);
            return current.text();
        }
        String more(String s) {
            characters.reset();
            characters.data = s;
            doctype.reset();
            doctype.name.append(s);
            String before = current.text();

            current = s.length() % 2 == 0 ? characters : doctype;
            return before + current.text();
        }
        String last() { return ((StartTag) start.reset()).text() + end.text(); }
    }
    public static void main(String[] args) {
        Builder b = new Builder();
        for (String s : List.of("p", "/p", "div", "/div")) System.out.println(b.process(s) + b.more(s));
        System.out.println(b.last() + new CData("x").text() + new CData("y").reset().text());
    }
}
