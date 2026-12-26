package library.java.text;

import java.text.ParseException;
import java.util.Locale;
import java.math.RoundingMode;

/** How numbers are written and read. */
public abstract class NumberFormat {
    protected boolean grouped;
    protected boolean onlyWhole;
    protected int leastWhole = 1;
    protected int mostWhole = Integer.MAX_VALUE;
    protected int leastPlaces;
    protected int mostPlaces = 3;
    protected RoundingMode rounding = RoundingMode.HALF_EVEN;

    public static NumberFormat getInstance() {
        return new DecimalFormat("#,##0.###");
    }

    public static NumberFormat getInstance(Locale language) {
        return getInstance();
    }

    public static NumberFormat getNumberInstance() {
        return getInstance();
    }

    public static NumberFormat getNumberInstance(Locale language) {
        return getInstance();
    }

    public static NumberFormat getIntegerInstance() {
        NumberFormat whole = new DecimalFormat("#,##0");
        whole.setParseIntegerOnly(true);
        return whole;
    }

    public static NumberFormat getIntegerInstance(Locale language) {
        return getIntegerInstance();
    }

    public static NumberFormat getPercentInstance() {
        return new DecimalFormat("#,##0%");
    }

    public static NumberFormat getPercentInstance(Locale language) {
        return getPercentInstance();
    }

    public static NumberFormat getCurrencyInstance() {
        return new DecimalFormat("$#,##0.00");
    }

    public static NumberFormat getCurrencyInstance(Locale language) {
        return getCurrencyInstance();
    }

    public abstract String format(double number);

    public abstract String format(long number);

    /** The number at the place in the text, which is after it then; null if there is none. */
    public abstract Double parse(String text, ParsePosition at);

    public Double parse(String text) throws ParseException {
        ParsePosition at = new ParsePosition(0);
        Double number = parse(text, at);
        if (number == null) {
            throw new ParseException("Unparseable number: \"" + text + "\"", at.getErrorIndex());
        }
        return number;
    }

    public boolean isGroupingUsed() {
        return grouped;
    }

    public void setGroupingUsed(boolean grouped) {
        this.grouped = grouped;
    }

    public boolean isParseIntegerOnly() {
        return onlyWhole;
    }

    public void setParseIntegerOnly(boolean only) {
        onlyWhole = only;
    }

    public int getMinimumIntegerDigits() {
        return leastWhole;
    }

    public void setMinimumIntegerDigits(int digits) {
        leastWhole = Math.max(digits, 0);
        mostWhole = Math.max(mostWhole, leastWhole);
    }

    public int getMaximumIntegerDigits() {
        return mostWhole;
    }

    public void setMaximumIntegerDigits(int digits) {
        mostWhole = Math.max(digits, 0);
        leastWhole = Math.min(leastWhole, mostWhole);
    }

    public int getMinimumFractionDigits() {
        return leastPlaces;
    }

    public void setMinimumFractionDigits(int digits) {
        leastPlaces = Math.max(digits, 0);
        mostPlaces = Math.max(mostPlaces, leastPlaces);
    }

    public int getMaximumFractionDigits() {
        return mostPlaces;
    }

    public void setMaximumFractionDigits(int digits) {
        mostPlaces = Math.max(digits, 0);
        leastPlaces = Math.min(leastPlaces, mostPlaces);
    }

    public RoundingMode getRoundingMode() {
        return rounding;
    }

    public void setRoundingMode(RoundingMode rounding) {
        this.rounding = rounding;
    }
}
