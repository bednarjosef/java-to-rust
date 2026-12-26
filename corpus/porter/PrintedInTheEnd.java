import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** What a `finally` says is said whatever goes wrong, also where a value is missing and nobody expects that. */
public class PrintedInTheEnd {
    static class Stop {
        final String name;
        Stop next;

        Stop(String name) {
            this.name = name;
        }
    }

    static int open = 0;

    static String afterNext(Stop stop) {
        open++;
        try {
            return stop.next.next.name;
        } finally {
            open--;
            System.out.println("asked " + stop.name + ", open " + open);
        }
    }

    static int seats(Map<String, Integer> cars, String name) {
        try {
            return cars.get(name) * 2;
        } finally {
            System.out.println("counted " + name);
        }
    }

    static int total(Map<String, Integer> cars, List<String> names) {
        int sum = 0;
        try {
            for (String n : names) {
                sum += seats(cars, n);
            }
        } finally {
            System.out.println("sum " + sum);
        }
        return sum;
    }

    public static void main(String[] args) {
        Stop a = new Stop("a");
        a.next = new Stop("b");
        a.next.next = new Stop("c");
        System.out.println(afterNext(a));
        try {
            System.out.println(afterNext(a.next));
        } catch (NullPointerException e) {
            System.out.println("the end of the line");
        }
        Map<String, Integer> cars = new HashMap<>();
        cars.put("red", 4);
        cars.put("blue", 3);
        List<String> names = new ArrayList<>(List.of("red", "blue"));
        System.out.println(total(cars, names));
        names.add("green");
        names.add("red");
        System.out.println(total(cars, names));
        System.out.println("never");
    }
}
