
/** Parts of texts with letters of more than one byte, up to their end and in the middle. */
public class PartsOfWideTexts {
    static void put(CharSequence s, StringBuilder out) {
        int len = s.length();
        out.append(s, 0, len);
        out.append('|');
        out.append(s, 1, len);
        out.append('|');
        if (len > 2) out.append(s, 1, 2);
        out.append('\n');
    }

    static boolean print(Object value, StringBuilder out, boolean trim, boolean first) {
        CharSequence text = value == null ? "null" : value instanceof CharSequence ? (CharSequence) value : value.toString();
        text = trim ? text.toString().trim() : text;
        int len = text.length();
        if (!first) out.append(',');
        else if (len == 0) return true;
        out.append(text, 0, len);
        return false;
    }

    public static void main(String[] args) {
        StringBuilder out = new StringBuilder();
        put("žluťoučký", out);
        put("kůň", out);
        put("ab", out);
        boolean first = true;
        for (Object o : new Object[] {"", " é ", 12, null, 'x', "día"}) {
            first &= print(o, out, true, first);
        }
        System.out.println(out);
    }
}
