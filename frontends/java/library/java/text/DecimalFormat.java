package library.java.text;

import java.util.Locale;
import library.java.math.RoundingMode;
import library.java.lang.Texts;

/** Numbers in the form that a pattern shows: {@code #,##0.00}. */
public class DecimalFormat extends NumberFormat {
    private DecimalFormatSymbols symbols;
    private int group;
    private double times = 1;
    private String before = "";
    private String after = "";
    private String beforeLess = "-";
    private String afterLess = "";

    public DecimalFormat() {
        this("#,##0.###");
    }

    public DecimalFormat(String pattern) {
        this(pattern, new DecimalFormatSymbols());
    }

    public DecimalFormat(String pattern, DecimalFormatSymbols symbols) {
        this.symbols = symbols;
        applyPattern(pattern);
    }

    public DecimalFormatSymbols getDecimalFormatSymbols() {
        return symbols;
    }

    public void setDecimalFormatSymbols(DecimalFormatSymbols symbols) {
        this.symbols = symbols;
    }

    public void setPositivePrefix(String text) {
        before = text;
    }

    public void setPositiveSuffix(String text) {
        after = text;
    }

    public void setNegativePrefix(String text) {
        beforeLess = text;
    }

    public void setNegativeSuffix(String text) {
        afterLess = text;
    }

    public int getGroupingSize() {
        return group;
    }

    public void setGroupingSize(int size) {
        group = size;
    }

    public void applyPattern(String pattern) {
        int less = end(pattern, 0, ";");
        String usual = pattern.substring(0, less);
        int from = end(usual, 0, "#0,.");
        int to = from;
        while (to < usual.length() && "#0,.".indexOf(usual.charAt(to)) >= 0) {
            to++;
        }
        before = plain(usual.substring(0, from));
        after = plain(usual.substring(to));
        times = after.contains("%") || before.contains("%") ? 100 : after.contains("\u2030") ? 1000 : 1;
        beforeLess = "-" + before;
        afterLess = after;
        if (less < pattern.length()) {
            String other = pattern.substring(less + 1);
            int start = end(other, 0, "#0,.");
            int stop = start;
            while (stop < other.length() && "#0,.".indexOf(other.charAt(stop)) >= 0) {
                stop++;
            }
            beforeLess = plain(other.substring(0, start));
            afterLess = plain(other.substring(stop));
        }
        digits(usual.substring(from, to), pattern);
    }

    /** Where the first of these characters is that does not stand for itself. */
    private static int end(String pattern, int from, String of) {
        boolean quoted = false;
        for (int i = from; i < pattern.length(); i++) {
            char c = pattern.charAt(i);
            if (c == '\'') {
                quoted = !quoted;
            } else if (!quoted && of.indexOf(c) >= 0) {
                return i;
            }
        }
        return pattern.length();
    }

    private static String plain(String text) {
        return text.replace("''", "\0").replace("'", "").replace('\0', '\'').replace('\u00a4', '$');
    }

    private void digits(String form, String pattern) {
        int point = form.indexOf('.');
        String whole = point < 0 ? form : form.substring(0, point);
        String places = point < 0 ? "" : form.substring(point + 1);
        if (places.indexOf(',') >= 0 || places.indexOf('.') >= 0 || places.contains("#0") || whole.replace(",", "").contains("0#")) {
            throw new IllegalArgumentException("Malformed pattern \"" + pattern + '"');
        }
        int comma = whole.lastIndexOf(',');
        group = comma < 0 ? 0 : whole.length() - comma - 1;
        grouped = comma >= 0;
        String shown = whole.replace(",", "").replace("#", "");
        leastWhole = shown.length();
        mostWhole = Integer.MAX_VALUE;
        leastPlaces = places.replace("#", "").length();
        mostPlaces = places.length();
        if (point > 0 && leastWhole == 0 && leastPlaces == 0) {
            leastWhole = 1;
        }
    }

    @Override
    public String format(long number) {
        if (times != 1) {
            return format((double) number);
        }
        String digits = Long.toString(number);
        boolean less = number < 0;
        return framed(less ? digits.substring(1) : digits, "0".repeat(leastPlaces), less);
    }

    @Override
    public String format(double number) {
        if (Double.isNaN(number)) {
            return "NaN";
        }
        boolean less = number < 0 || number == 0 && 1 / number < 0;
        double size = Math.abs(number * times);
        if (Double.isInfinite(size)) {
            return less ? beforeLess + "\u221e" + afterLess : before + "\u221e" + after;
        }
        String digits = Texts.fixed(rounded(size, less), mostPlaces);
        int point = digits.indexOf('.');
        String places = point < 0 ? "" : digits.substring(point + 1);
        int kept = places.length();
        while (kept > leastPlaces && places.charAt(kept - 1) == '0') {
            kept--;
        }
        return framed(point < 0 ? digits : digits.substring(0, point), places.substring(0, kept), less);
    }

    /** The nearest number with the places that are shown, or the one that is rounded to instead. */
    private double rounded(double size, boolean less) {
        double near = Double.parseDouble(Texts.fixed(size, mostPlaces));
        if (rounding == RoundingMode.HALF_EVEN || near == size) {
            return size;
        }
        double unit = Math.pow(10, -mostPlaces);
        // Only what has few binary places, too, is as near to one number as to the other.
        boolean half = size * 2 / unit % 2 == 1 && size * Math.pow(2, mostPlaces + 1) % 1 == 0;
        boolean up = switch (rounding) {
            case UP -> true;
            case CEILING -> !less;
            case FLOOR -> less;
            case HALF_UP -> half || near > size;
            case HALF_DOWN -> !half && near > size;
            default -> false;
        };
        if (up) {
            return near > size ? near : near + unit;
        }
        return near < size ? near : near - unit;
    }

    /** The number with what stands around it and between its digits. */
    private String framed(String whole, String places, boolean less) {
        String digits = whole;
        if (digits.equals("0") && leastWhole == 0 && !places.isEmpty()) {
            digits = "";
        }
        if (digits.length() < leastWhole) {
            digits = "0".repeat(leastWhole - digits.length()) + digits;
        }
        if (digits.length() > mostWhole) {
            digits = digits.substring(digits.length() - mostWhole);
        }
        StringBuilder out = new StringBuilder(less ? beforeLess : before);
        for (int i = 0; i < digits.length(); i++) {
            if (i > 0 && grouped && group > 0 && (digits.length() - i) % group == 0) {
                out.append(symbols.getGroupingSeparator());
            }
            out.append(digits.charAt(i));
        }
        if (!places.isEmpty()) {
            out.append(symbols.getDecimalSeparator()).append(places);
        }
        return out.append(less ? afterLess : after).toString();
    }

    @Override
    public Double parse(String text, ParsePosition at) {
        int from = at.getIndex();
        boolean less = text.startsWith(beforeLess, from) && !(text.startsWith(before, from) && before.length() > beforeLess.length());
        if (!less && !text.startsWith(before, from)) {
            at.setErrorIndex(from);
            return null;
        }
        int i = from + (less ? beforeLess : before).length();
        StringBuilder digits = new StringBuilder();
        boolean point = false;
        while (i < text.length()) {
            char c = text.charAt(i);
            if (c >= '0' && c <= '9') {
                digits.append(c);
            } else if (c == symbols.getDecimalSeparator() && !point && !onlyWhole) {
                point = true;
                digits.append('.');
            } else if (!(c == symbols.getGroupingSeparator() && grouped && !point && digits.length() > 0 && i + 1 < text.length()
                    && Character.isDigit(text.charAt(i + 1)))) {
                break;
            }
            i++;
        }
        String end = less ? afterLess : after;
        if (digits.length() == 0 || digits.length() == 1 && point || !text.startsWith(end, i)) {
            at.setErrorIndex(from);
            return null;
        }
        at.setIndex(i + end.length());
        double number = Double.parseDouble(digits.toString()) / times;
        return less ? -number : number;
    }
}
