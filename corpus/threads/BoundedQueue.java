import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;
import java.util.concurrent.locks.Condition;
import java.util.concurrent.locks.Lock;
import java.util.concurrent.locks.ReentrantLock;

// A queue with room for a few: who puts something in waits until there is room, who takes something out
// until there is something. Conditions of a lock say who has to look again.
public class BoundedQueue {
    private final Deque<Integer> items = new ArrayDeque<>();
    private final int room;
    private final Lock lock = new ReentrantLock();
    private final Condition notFull = lock.newCondition();
    private final Condition notEmpty = lock.newCondition();
    private int most;

    BoundedQueue(int room) {
        this.room = room;
    }

    private boolean isFull() {
        return items.size() >= room;
    }

    void put(int item) throws InterruptedException {
        lock.lock();
        try {
            while (isFull()) {
                notFull.await();
            }
            items.addLast(item);
            most = Math.max(most, items.size());
            notEmpty.signal();
        } finally {
            lock.unlock();
        }
    }

    int take() throws InterruptedException {
        lock.lock();
        try {
            while (items.isEmpty()) {
                notEmpty.await();
            }
            int item = items.removeFirst();
            notFull.signalAll();
            return item;
        } finally {
            lock.unlock();
        }
    }

    int most() {
        lock.lock();
        try {
            return most;
        } finally {
            lock.unlock();
        }
    }

    public static void main(String[] args) throws InterruptedException {
        BoundedQueue queue = new BoundedQueue(3);
        List<Integer> taken = new ArrayList<>();
        Thread producer = new Thread(() -> {
            try {
                for (int i = 1; i <= 50; i++) {
                    queue.put(i * i);
                }
                queue.put(-1);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        });
        producer.start();
        int item = queue.take();
        while (item >= 0) {
            taken.add(item);
            item = queue.take();
        }
        producer.join();
        int sum = 0;
        for (int n : taken) {
            sum += n;
        }
        System.out.println(taken.size() + " taken, " + sum + " in all, the last is " + taken.get(taken.size() - 1));
        System.out.println(queue.most() <= 3 ? "never too many" : "too many");
    }
}
