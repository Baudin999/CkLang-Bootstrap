mod Main

record Account { balance: Int, limit: Int }

fn main() -> Int {
   let mut acct = Account { balance: 100, limit: 200 };
   acct.balance with mut acct.balance + 50;
   acct.balance
}
