// Threads that let others go on while they wait for a number, as many as the machine has cores at most.
public class WaitingItsTurn {
    static volatile int turn;
    static final StringBuilder said = new StringBuilder();

    static void speak(int number, int of, int rounds) {
        for (int round = 0; round < rounds; round++) {
            while (turn % of != number) {
                if (number == 0) {
                    Thread.onSpinWait();
                } else {
                    Thread.yield();
                }
            }
            said.append((char) ('a' + number)).append(round);
            turn++;
        }
    }

    public static void main(String[] args) throws InterruptedException {
        Thread first = new Thread(() -> speak(0, 3, 4));
        Thread second = new Thread(() -> speak(1, 3, 4));
        Thread third = new Thread(() -> speak(2, 3, 4));
        third.start();
        second.start();
        first.start();
        first.join();
        second.join();
        third.join();
        System.out.println(said + " after " + turn);
        int cores = Runtime.getRuntime().availableProcessors();
        System.out.println(cores > 0 ? "some cores" : "no cores");
        int workers = Math.min(4, Runtime.getRuntime().availableProcessors() * 4);
        System.out.println(workers + " workers");
    }
}
