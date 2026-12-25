/** What a program works out and nobody looks at, tests that never hold, and objects that hold nothing. */
public class NothingToTell {
    static class Doubler {
        int twice(int n) {
            return 2 * n;
        }

        int thrice(int n) {
            return 3 * n;
        }
    }

    static int calls;

    static int counted(int n) {
        calls++;
        return n;
    }

    /** The sum of the digits, with others that are not asked for. */
    static int digits(int n) {
        int sum = 0;
        int octal = 0;
        int place = 1;
        int last = 0;
        while (n > 0) {
            octal += n % 8 * place;
            place *= 10;
            sum += n % 10;
            last = counted(n);
            n /= 10;
        }
        return sum;
    }

    static double first(double[] numbers) {
        double sum = 0;
        for (double number : numbers) {
            sum += number;
        }
        return numbers[0];
    }

    /** A place in a table, or -1 where there is none. */
    static int place(int row, int column, int rows, int columns) {
        if (row < 0 || row >= rows || column < 0 || column >= columns) {
            return -1;
        }
        return row * columns + column;
    }

    static char at(String text, int position) {
        if (position < 0) {
            throw new IllegalArgumentException("no position: " + position);
        }
        return position <= 0 ? '^' : text.charAt(position - 1);
    }

    /** The numbers down to zero: what ends the loop is below that. */
    static String down(int from) {
        StringBuilder text = new StringBuilder();
        for (int i = from; i >= 0; i--) {
            text.append(place(i, 0, from, 2)).append(' ');
        }
        return text.toString();
    }

    public static void main(String[] args) {
        Doubler doubler = new Doubler();
        System.out.println(doubler.twice(4));
        doubler = new Doubler();
        System.out.println(doubler.thrice(5));
        System.out.println(digits(9876) + " " + calls);
        System.out.println(first(new double[] {1.5, 2.5}));
        for (int row = 0; row < 3; row++) {
            for (int column = 0; column < 4; column++) {
                System.out.print(place(row, column, 2, 3) + " ");
            }
        }
        System.out.println();
        String text = "position";
        for (int i = 0; i <= text.length(); i++) {
            System.out.print(at(text, i));
        }
        System.out.println();
        System.out.println(down(3));
    }
}
