import java.util.List;

/** Objects that write to a text that somebody else has begun, and goes on with after them. */
public class LentTexts {
    static class Sheet {
        final StringBuilder out;
        final int width;
        int lines;

        Sheet(StringBuilder out, int width) {
            this.out = out;
            this.width = width;
        }

        static Sheet of(StringBuilder out, boolean wide) {
            if (wide) {
                return new Wide(out);
            }
            return new Sheet(out, 8);
        }

        Sheet row(String name) {
            out.append(name);
            for (int i = name.length(); i < width; i++) {
                out.append(' ');
            }
            out.append("|\n");
            lines++;
            return this;
        }

        void rows(List<String> names) {
            for (String name : names) {
                row(name);
            }
        }
    }

    static class Wide extends Sheet {
        Wide(StringBuilder out) {
            super(out, 12);
        }

        @Override
        Sheet row(String name) {
            out.append("* ");
            return super.row(name);
        }
    }

    static int write(StringBuilder out, List<String> names, boolean wide) {
        out.append(names.size()).append(" names\n");
        Sheet sheet = Sheet.of(out, wide);
        if (names.isEmpty()) {
            return -1;
        }
        sheet.rows(names);
        out.append(sheet.lines).append(" lines\n");
        return sheet.lines + out.length();
    }

    static void ends(StringBuilder out, int most) {
        for (int i = 0; i < most; i++) {
            new Sheet(out, i).row("" + i).row("end");
            out.append(i % 2 == 0 ? "\n" : "--\n");
        }
    }

    static String page(List<String> names) {
        StringBuilder page = new StringBuilder("Page\n");
        for (String name : names) {
            Sheet sheet = new Sheet(page, name.length() + 1);
            sheet.row(name);
            if (sheet.lines > 1) {
                page.append("never\n");
            }
        }
        return page.toString();
    }

    public static void main(String[] args) {
        StringBuilder all = new StringBuilder("Begin\n");
        int size = write(all, List.of("Ada", "Grace"), false);
        size += write(all, List.of("Alan"), true);
        size += write(all, List.of(), true);
        ends(all, 3);
        all.append(size).append('\n').append(page(List.of("Edsger", "Barbara")));
        System.out.println(all);
    }
}
