package library.java.text;

import java.util.Locale;

/** What stands between the parts of a number. */
public class DecimalFormatSymbols {
    private char decimalSeparator = '.';
    private char groupingSeparator = ',';

    public DecimalFormatSymbols() {}

    public DecimalFormatSymbols(Locale language) {}

    public static DecimalFormatSymbols getInstance() {
        return new DecimalFormatSymbols();
    }

    public static DecimalFormatSymbols getInstance(Locale language) {
        return new DecimalFormatSymbols();
    }

    public char getDecimalSeparator() {
        return decimalSeparator;
    }

    public void setDecimalSeparator(char separator) {
        decimalSeparator = separator;
    }

    public char getGroupingSeparator() {
        return groupingSeparator;
    }

    public void setGroupingSeparator(char separator) {
        groupingSeparator = separator;
    }
}
