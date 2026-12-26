import java.util.Arrays;

/** Arrays that a copy with one place more takes the place of, some of which others hold on to. */
public class ArraysThatGrowByOne {
    static class Guests {
        private String[] names = new String[0];

        void add(String name) {
            for (String there : names) {
                if (there.equals(name)) {
                    System.out.println(name + " is there");
                    return;
                }
            }
            names = Arrays.copyOf(names, names.length + 1);
            names[names.length - 1] = name;
        }

        String all() {
            return names.length + ": " + String.join(", ", names);
        }
    }

    static class Log {
        private int[] marks = {1};

        /** Whoever asked has what was there then. */
        int[] add(int mark) {
            int[] before = marks;
            marks = Arrays.copyOf(marks, marks.length + 1);
            marks[marks.length - 1] = mark;
            return before;
        }
    }

    static int[] with(int[] numbers, int number) {
        numbers = Arrays.copyOf(numbers, numbers.length + 1);
        numbers[numbers.length - 1] = number;
        return numbers;
    }

    static int[] even(int[] numbers) {
        int[] even = {};
        for (int number : numbers) {
            if (number % 2 == 0) {
                even = Arrays.copyOf(even, even.length + 1);
                even[even.length - 1] = number;
            }
        }
        return even;
    }

    /** The loop goes over the array that was there when it began. */
    static int[] doubled(int... numbers) {
        int[] all = {numbers[0], numbers[1]};
        for (int number : all) {
            all = Arrays.copyOf(all, all.length + 1);
            all[all.length - 1] = number * 2;
        }
        return all;
    }

    public static void main(String[] args) {
        Guests guests = new Guests();
        for (String name : new String[] {"Ada", "Bob", "Ada", "Cid"}) {
            guests.add(name);
        }
        System.out.println(guests.all());
        Log log = new Log();
        int[] first = log.add(5);
        int[] second = log.add(6);
        first[0] = 9;
        System.out.println(Arrays.toString(first) + " " + Arrays.toString(second) + " " + Arrays.toString(log.marks));
        int[] numbers = {4, 7, 10};
        System.out.println(Arrays.toString(with(numbers, 12)) + " " + numbers.length);
        System.out.println(Arrays.toString(even(numbers)) + " " + Arrays.toString(doubled(3, 5)));
    }
}
