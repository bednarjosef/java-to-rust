/** Function values that are called at once, and that may fail. */
public class FailsInAFunctionValue {
    interface Task {
        void run() throws Exception;
    }

    static double angle(double n) {
        if (n > 1.0) {
            throw new IllegalArgumentException("no angle has the sine " + n);
        }
        return Math.asin(n);
    }

    static void works(Task task) throws Exception {
        task.run();
        System.out.println("works");
    }

    static void fails(Task task) throws Exception {
        try {
            task.run();
        } catch (IllegalArgumentException e) {
            System.out.println("fails: " + e.getMessage());
        }
    }

    public static void main(String[] args) throws Exception {
        double a = args.length + 1.5;
        fails(() -> angle(a * 2));
        works(() -> angle(a / 2));
    }
}
