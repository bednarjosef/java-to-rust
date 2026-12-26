import java.text.DecimalFormat;
import java.text.DecimalFormatSymbols;
import java.text.NumberFormat;
import java.text.ParseException;
import java.text.ParsePosition;
import java.util.List;
import java.util.Locale;

/** A price list whose columns have forms of their own, and an entry field that reads them back. */
public class FormsOfNumbers {
    record Item(String name, double price, long sold, double share) {}

    private static final DecimalFormat PRICE = new DecimalFormat("#,##0.00", new DecimalFormatSymbols(Locale.US));
    private static final DecimalFormat SHARE = new DecimalFormat("0.#%", new DecimalFormatSymbols(Locale.US));

    static String column(NumberFormat form, double[] values) {
        StringBuilder out = new StringBuilder();
        for (double value : values) {
            out.append('[').append(form.format(value)).append(']');
        }
        return out.toString();
    }

    static double entered(String text) {
        ParsePosition at = new ParsePosition(0);
        Number number = NumberFormat.getNumberInstance(Locale.US).parse(text, at);
        if (number == null || at.getIndex() < text.length()) {
            throw new IllegalArgumentException("no number: " + text + " at " + at.getIndex());
        }
        return number.doubleValue();
    }

    public static void main(String[] args) {
        List<Item> items = List.of(new Item("lamp", 1249.5, 1200300, 0.125), new Item("bulb", 0.999, 7, 0.8751), new Item("cord", 12, 0, 0));
        double all = 0;
        for (Item item : items) {
            all += item.price() * item.sold();
            System.out.println(item.name() + " " + PRICE.format(item.price()) + " " + PRICE.format(item.sold()) + " " + SHARE.format(item.share()));
        }
        System.out.println(PRICE.format(all) + " " + PRICE.format(-all));

        double[] values = {0, 0.5, -3.14159, 1234567.891, 1e7, 2.675};
        for (String pattern : new String[] {"0", "#.##", "000.0", "$#,##0.0", "0.00;(0.00)", "0.0 kg", "#,##0.###"}) {
            System.out.println(pattern + " " + column(new DecimalFormat(pattern, new DecimalFormatSymbols(Locale.US)), values));
        }
        NumberFormat form = NumberFormat.getInstance(Locale.US);
        form.setMaximumFractionDigits(1);
        form.setMinimumFractionDigits(1);
        form.setGroupingUsed(false);
        System.out.println(column(form, values));

        for (String text : List.of("1,234.5", "-7", "12x", "x", ".5")) {
            try {
                System.out.println(entered(text));
            } catch (IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
        try {
            System.out.println(NumberFormat.getInstance(Locale.US).parse("25% off").intValue());
            System.out.println(PRICE.parse("none"));
        } catch (ParseException e) {
            System.out.println(e.getMessage() + " at " + e.getErrorOffset());
        }
    }
}
