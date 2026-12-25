/** A parameter that a loop replaces with a part of what it has just made. */
public class GoesOnWithAPart {
    static final class Number {
        final int value;
        final String name;

        Number(int value) {
            this.value = value;
            this.name = "<" + value + ">";
        }

        Number[] split() {
            return new Number[] {new Number(value / 10), new Number(value % 10)};
        }
    }

    static String digits(Number number) {
        String out = "";
        while (number.value > 0) {
            Number[] parts = number.split();
            out = parts[1].name + out;
            number = parts[0];
        }
        return out;
    }

    public static void main(String[] args) {
        Number start = new Number(args.length + 4071);
        System.out.println(digits(start) + " " + start.name);
        System.out.println(digits(new Number(0)) + "|" + digits(new Number(9)));
    }
}
