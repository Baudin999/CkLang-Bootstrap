mod Main

record Account { balance: Int, limit: Int }

fn main() -> Int {
   let acct = Account { balance: 100, limit: 200 };
   let raised = acct with { limit: 250 };
   raised.limit - acct.limit
}
