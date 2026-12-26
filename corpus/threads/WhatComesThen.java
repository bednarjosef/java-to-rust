import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Tasks that say what is to be done with what they give. */
public class WhatComesThen {
    record Offer(String shop, int price) {}

    static Offer ask(String shop, int item) {
        return new Offer(shop, shop.length() * 10 + item * 3);
    }

    static int squares(int to) {
        int sum = 0;
        for (int i = 1; i <= to; i++) {
            sum += i * i;
        }
        return sum;
    }

    static Offer lower(Offer a, Offer b) {
        return a.price() <= b.price() ? a : b;
    }

    public static void main(String[] args) throws Exception {
        CompletableFuture<String> answer = CompletableFuture.supplyAsync(() -> squares(10))
                .thenApply(n -> n + 1)
                .thenApply(n -> "the answer is " + n);
        System.out.println(answer.join());

        ExecutorService pool = Executors.newFixedThreadPool(2);
        CompletableFuture<Offer> best = CompletableFuture.supplyAsync(() -> ask("North", 2), pool)
                .thenCombine(CompletableFuture.supplyAsync(() -> ask("Mill", 4), pool), WhatComesThen::lower);
        System.out.println("best: " + best.get());

        CompletableFuture<Integer> left = CompletableFuture.supplyAsync(() -> squares(20), pool);
        CompletableFuture<Integer> right = CompletableFuture.supplyAsync(() -> squares(30), pool);
        CompletableFuture<Integer> both = left.thenCombine(right, Integer::sum);
        System.out.println(both.join() + " " + left.join());

        List<CompletableFuture<Integer>> all = new ArrayList<>();
        for (int i = 1; i <= 4; i++) {
            int to = i;
            all.add(CompletableFuture.supplyAsync(() -> squares(to), pool).thenApply(n -> n * 2));
        }
        int total = 0;
        for (CompletableFuture<Integer> one : all) {
            total += one.join();
        }
        System.out.println(total);
        pool.shutdown();
    }
}
