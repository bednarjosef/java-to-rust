package shop.model;

public final class Money {
    public static final int CENTS = 100;

    private Money() {
    }

    public static String show(long cents) {
        return cents / CENTS + "." + String.format("%02d", cents % CENTS);
    }

    public static long total(long... amounts) {
        long sum = 0;
        for (long a : amounts) {
            sum += a;
        }
        return sum;
    }
}
