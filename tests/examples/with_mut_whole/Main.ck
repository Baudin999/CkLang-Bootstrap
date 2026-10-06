mod Main

record Account { balance: Int, limit: Int }

fn main() -> Int {
   let mut acct = Account { balance: 100, limit: 200 };
   acct with mut Account { balance: 0, limit: 250 };
   acct.balance + acct.limit
}
