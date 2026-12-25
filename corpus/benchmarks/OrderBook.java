import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.Deque;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Random;
import java.util.TreeMap;
import java.util.stream.Collectors;

/** A market for a few products: orders match others by price, then by age, and accounts settle. */
public class OrderBook {
    static final int DEFAULT_ORDERS = 2_000_000;

    enum Side {
        BUY, SELL;

        Side other() {
            return this == BUY ? SELL : BUY;
        }
    }

    static class Account {
        private final String name;
        private long cash;
        private final Map<String, Integer> holdings = new TreeMap<>();
        private int trades = 0;

        Account(String name, long cash) {
            this.name = name;
            this.cash = cash;
        }

        String getName() {
            return name;
        }

        long getCash() {
            return cash;
        }

        int getTrades() {
            return trades;
        }

        void settle(String product, int quantity, long price, Side side) {
            int sign = side == Side.BUY ? 1 : -1;
            cash -= sign * quantity * price;
            holdings.merge(product, sign * quantity, Integer::sum);
            trades++;
        }

        int holding(String product) {
            return holdings.getOrDefault(product, 0);
        }
    }

    static class Order {
        private final long id;
        private final Account account;
        private final Side side;
        private final long price;
        private int open;

        Order(long id, Account account, Side side, long price, int quantity) {
            this.id = id;
            this.account = account;
            this.side = side;
            this.price = price;
            this.open = quantity;
        }

        boolean accepts(long other) {
            return side == Side.BUY ? other <= price : other >= price;
        }

        void fill(int quantity) {
            open -= quantity;
        }

        boolean isFilled() {
            return open == 0;
        }
    }

    record Trade(long buyId, long sellId, String product, int quantity, long price) {
        long value() {
            return quantity * price;
        }
    }

    static class Book {
        private final String product;
        private final TreeMap<Long, Deque<Order>> buys = new TreeMap<>();
        private final TreeMap<Long, Deque<Order>> sells = new TreeMap<>();
        private final Map<Long, Order> byId = new HashMap<>();

        Book(String product) {
            this.product = product;
        }

        private TreeMap<Long, Deque<Order>> levels(Side side) {
            return side == Side.BUY ? buys : sells;
        }

        /** The orders that go first: the highest price to buy, the lowest to sell. */
        private Map.Entry<Long, Deque<Order>> best(Side side) {
            return side == Side.BUY ? buys.lastEntry() : sells.firstEntry();
        }

        List<Trade> submit(Order order) {
            List<Trade> trades = new ArrayList<>();
            TreeMap<Long, Deque<Order>> opposite = levels(order.side.other());
            while (!order.isFilled() && !opposite.isEmpty()) {
                Map.Entry<Long, Deque<Order>> best = best(order.side.other());
                if (!order.accepts(best.getKey())) {
                    break;
                }
                Deque<Order> queue = best.getValue();
                Order resting = queue.peekFirst();
                int quantity = Math.min(order.open, resting.open);
                order.fill(quantity);
                resting.fill(quantity);
                Order buy = order.side == Side.BUY ? order : resting;
                Order sell = order.side == Side.BUY ? resting : order;
                trades.add(new Trade(buy.id, sell.id, product, quantity, resting.price));
                buy.account.settle(product, quantity, resting.price, Side.BUY);
                sell.account.settle(product, quantity, resting.price, Side.SELL);
                if (resting.isFilled()) {
                    queue.pollFirst();
                    byId.remove(resting.id);
                    if (queue.isEmpty()) {
                        opposite.remove(best.getKey());
                    }
                }
            }
            if (!order.isFilled()) {
                levels(order.side).computeIfAbsent(order.price, price -> new ArrayDeque<>()).addLast(order);
                byId.put(order.id, order);
            }
            return trades;
        }

        boolean cancel(long id) {
            Order order = byId.remove(id);
            if (order == null) {
                return false;
            }
            Deque<Order> queue = levels(order.side).get(order.price);
            queue.remove(order);
            if (queue.isEmpty()) {
                levels(order.side).remove(order.price);
            }
            return true;
        }

        Optional<Long> bestPrice(Side side) {
            return levels(side).isEmpty() ? Optional.empty() : Optional.of(best(side).getKey());
        }

        int openOrders() {
            return byId.size();
        }
    }

    static class Market {
        private final Map<String, Book> books = new HashMap<>();
        private final List<Account> accounts = new ArrayList<>();
        private final Map<String, Long> volume = new HashMap<>();
        private long tradeCount = 0;
        private long checksum = 7;

        Account open(String name, long cash) {
            Account account = new Account(name, cash);
            accounts.add(account);
            return account;
        }

        void submit(String product, Order order) {
            Book book = books.computeIfAbsent(product, Book::new);
            for (Trade trade : book.submit(order)) {
                tradeCount++;
                volume.merge(product, trade.value(), Long::sum);
                checksum = checksum * 31 + trade.buyId() * 17 + trade.sellId() + trade.quantity();
            }
        }

        boolean cancel(String product, long id) {
            Book book = books.get(product);
            return book != null && book.cancel(id);
        }

        void report(List<String> products) {
            for (String product : products) {
                Book book = books.get(product);
                System.out.printf("%-6s volume %d, %d open, buy %s, sell %s%n", product,
                        volume.getOrDefault(product, 0L), book.openOrders(),
                        book.bestPrice(Side.BUY).map(String::valueOf).orElse("-"),
                        book.bestPrice(Side.SELL).map(String::valueOf).orElse("-"));
            }
            List<Account> richest = accounts.stream()
                    .sorted(Comparator.comparingLong(Account::getCash).reversed().thenComparing(Account::getName))
                    .limit(3)
                    .collect(Collectors.toList());
            for (Account account : richest) {
                System.out.println(account.getName() + " has " + account.getCash() + " after "
                        + account.getTrades() + " trades, wheat " + account.holding("wheat"));
            }
            long total = accounts.stream().mapToLong(Account::getCash).sum();
            System.out.println("Trades: " + tradeCount + ", cash: " + total + ", checksum: " + checksum);
        }
    }

    public static void main(String[] args) {
        int orders = args.length > 0 ? Integer.parseInt(args[0]) : DEFAULT_ORDERS;
        Random random = new Random(11);
        Market market = new Market();
        List<String> products = List.of("wheat", "corn", "rice", "oats");
        List<Account> accounts = new ArrayList<>();
        for (int i = 0; i < 50; i++) {
            accounts.add(market.open("account" + i, 1_000_000));
        }
        int cancelled = 0;
        for (int i = 0; i < orders; i++) {
            String product = products.get(random.nextInt(products.size()));
            if (i > 100 && random.nextInt(5) == 0) {
                if (market.cancel(product, i - 1 - random.nextInt(100))) {
                    cancelled++;
                }
                continue;
            }
            Side side = random.nextBoolean() ? Side.BUY : Side.SELL;
            long price = 100 + random.nextInt(20) + (side == Side.BUY ? -4 : 4);
            Account account = accounts.get(random.nextInt(accounts.size()));
            market.submit(product, new Order(i, account, side, price, 1 + random.nextInt(50)));
        }
        market.report(products);
        System.out.println("Cancelled: " + cancelled);
    }
}
