/** Texts that grow by what is worked out from them, or while it is worked out. */
public class TextsAddedToThemselves {
    private final StringBuilder out = new StringBuilder();
    private String path = "";

    private int column() {
        return out.length();
    }

    private String cell(String text) {
        out.append('|');
        return text + "@" + column();
    }

    void table() {
        out.setLength(0);
        out.append("id").append(column()).append(" name").append(column());
        out.append("(").append(cell("a")).append(")").append(cell("b"));
        System.out.println(out + " " + out.length());
    }

    static String doubled(String start) {
        StringBuilder sb = new StringBuilder(start);
        sb.append(sb.length()).append(sb).append(sb.length());
        sb.append(sb.charAt(0)).append("-").append(sb.indexOf("-"));
        return sb.toString();
    }

    static String twice(String s) {
        s += s += "b";
        s = s + (s + "c") + s.length();
        return s;
    }

    private String enter(String name) {
        path = path + "/" + name;
        return path;
    }

    void walk() {
        path = "root";
        path += enter("a");
        System.out.println(path);
        path = path + ":" + enter("b") + ":" + path;
        System.out.println(path);
    }

    public static void main(String[] args) {
        TextsAddedToThemselves t = new TextsAddedToThemselves();
        t.table();
        t.walk();
        System.out.println(doubled("q") + " " + twice("a"));
        t.table();
        t.walk();
        System.out.println(doubled("xyz") + " " + twice(""));
    }
}
